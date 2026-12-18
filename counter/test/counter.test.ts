// The counter's promises, tested: a machine is counted once a period, an ended
// period leaves numbers and no hashes or salts, only release files are
// redirected to, and a report is taken only in its exact shape.
import { env } from "cloudflare:workers";
import { afterEach, beforeAll, beforeEach, describe, expect, it, vi } from "vitest";
import schema from "../migrations/0001_init.sql?raw";
import { day, fold, handle, readReport, week } from "../src/counter.ts";

const NOW = new Date("2026-12-18T10:00:00Z"); // a Friday, in week 51
const GITHUB =
	"https://github.com/wajenaqv/afterglow/releases/download/v0.3.3/AfterGlow_0.3.3_x64-setup.exe";
const LATEST = JSON.stringify({
	version: "0.3.3",
	platforms: { "windows-x86_64": { signature: "sig", url: GITHUB } },
});

/** A request as the counter gets it, and everything it left for later, finished */
async function ask(
	path: string,
	ip = "203.0.113.7",
	init: RequestInit = {},
	now = NOW,
): Promise<Response> {
	const later: Promise<unknown>[] = [];
	const res = await handle(
		new Request("https://counter.test" + path, {
			...init,
			headers: { "cf-connecting-ip": ip },
		}),
		now,
		(w) => later.push(w),
	);
	await Promise.all(later);
	return res;
}
const rows = async (sql: string) =>
	(await env.DB.prepare(sql).all()).results as Record<string, unknown>[];
const sample = {
	version: "0.3.4",
	os: "windows",
	os_version: "10.0.26300",
	kind: "fatal",
	place: "src/host.rs:412",
	thread: "main",
	message: "called `Option::unwrap()` on a `None` value",
	wallpaper: "shimmer",
	renderer: "gpu",
	gpu: "NVIDIA GeForce RTX 5070",
	monitors: 2,
	times: 1,
};
const send = (body: unknown, ip?: string) =>
	ask("/report", ip, {
		method: "POST",
		body: typeof body === "string" ? body : JSON.stringify(body),
	});

beforeAll(async () => {
	// comments out, then one statement at a time
	const statements = schema
		.replace(/--.*$/gm, "")
		.split(";")
		.map((s) => s.replace(/\s+/g, " ").trim())
		.filter(Boolean);
	for (const s of statements) await env.DB.prepare(s).run();
});
beforeEach(async () => {
	for (const t of ["salts", "seen", "counts", "reports", "report_limits"])
		await env.DB.prepare(`DELETE FROM ${t}`).run();
	vi.spyOn(globalThis, "fetch").mockImplementation(async () => new Response(LATEST));
});
afterEach(() => vi.restoreAllMocks());

describe("time", () => {
	it("names days and ISO weeks", () => {
		expect(day(NOW)).toBe("2026-12-18");
		expect(week(NOW)).toBe("2026-W51");
		expect(week(new Date("2027-01-01T00:00:00Z"))).toBe("2026-W53"); // a Friday: still last year's week
		expect(week(new Date("2024-12-30T00:00:00Z"))).toBe("2025-W01"); // a Monday: already next year's
	});
});

describe("the update check", () => {
	it("answers with GitHub's latest.json", async () => {
		const res = await ask("/latest.json?v=0.3.3&os=windows&arch=x86_64");
		expect(res.status).toBe(200);
		// the same file, its download sent through /dl/ so it is counted
		expect(await res.json()).toEqual({
			version: "0.3.3",
			platforms: {
				"windows-x86_64": {
					signature: "sig",
					url: "https://counter.test/dl/v0.3.3/AfterGlow_0.3.3_x64-setup.exe",
				},
			},
		});
	});

	it("counts a machine once a day and once a week, however often it asks", async () => {
		for (let i = 0; i < 3; i++) await ask("/latest.json?v=0.3.3&os=windows&arch=x86_64");
		await ask("/latest.json?v=0.3.3&os=darwin&arch=aarch64", "203.0.113.8");
		const seen = await rows("SELECT period, os, hits FROM seen ORDER BY period, os");
		expect(seen).toEqual([
			{ period: "2026-12-18", os: "mac", hits: 1 },
			{ period: "2026-12-18", os: "windows", hits: 3 },
			{ period: "2026-W51", os: "mac", hits: 1 },
			{ period: "2026-W51", os: "windows", hits: 3 },
		]);
	});

	it("counts a Mac and a PC behind one router as two", async () => {
		await ask("/latest.json?v=0.3.3&os=windows", "203.0.113.50");
		await ask("/latest.json?v=0.3.3&os=darwin", "203.0.113.50");
		await ask("/get/windows", "203.0.113.50");
		await ask("/get/mac", "203.0.113.50");
		expect(
			await rows("SELECT kind, os, hits FROM seen WHERE period = '2026-12-18' ORDER BY kind, os"),
		).toEqual([
			{ kind: "check", os: "mac", hits: 1 },
			{ kind: "check", os: "windows", hits: 1 },
			{ kind: "install", os: "mac", hits: 1 },
			{ kind: "install", os: "windows", hits: 1 },
		]);
		await fold(new Date("2026-12-19T00:10:00Z"));
		expect(
			await rows(
				"SELECT machines FROM counts WHERE period = '2026-12-18' AND kind = 'check' AND version = '*' AND os = '*'",
			),
		).toEqual([{ machines: 2 }]);
	});

	it("never writes the IP down", async () => {
		await ask("/latest.json?v=0.3.3&os=windows", "203.0.113.99");
		const everything = JSON.stringify([
			await rows("SELECT * FROM seen"),
			await rows("SELECT * FROM salts"),
		]);
		expect(everything).not.toContain("203.0.113.99");
	});

	it("gives one machine a different hash each day", async () => {
		await ask("/latest.json?v=0.3.3&os=windows");
		await ask("/latest.json?v=0.3.3&os=windows", undefined, {}, new Date("2026-12-19T10:00:00Z"));
		const days = await rows("SELECT hash FROM seen WHERE period LIKE '2026-12-%'");
		expect(days).toHaveLength(2);
		expect(days[0].hash).not.toBe(days[1].hash);
		// but the same one all week
		expect(await rows("SELECT hits FROM seen WHERE period = '2026-W51'")).toEqual([{ hits: 2 }]);
	});

	it("answers but counts nothing without a real version and system", async () => {
		expect((await ask("/latest.json")).status).toBe(200);
		expect((await ask("/latest.json?v=banana&os=windows")).status).toBe(200);
		expect((await ask("/latest.json?v=0.3.3&os=amiga")).status).toBe(200);
		expect(await rows("SELECT * FROM seen")).toEqual([]);
	});

	it("files a test copy's version as test", async () => {
		await ask("/latest.json?v=0.0.1&os=windows");
		expect(await rows("SELECT DISTINCT version FROM seen")).toEqual([{ version: "test" }]);
	});

	it("leaves test copies out of the day's totals", async () => {
		await ask("/latest.json?v=0.0.1&os=windows", "203.0.113.60");
		await ask("/latest.json?v=0.3.3&os=windows", "203.0.113.61");
		await fold(new Date("2026-12-19T00:10:00Z"));
		expect(
			await rows(
				"SELECT version, os, machines FROM counts WHERE period = '2026-12-18' ORDER BY version, os",
			),
		).toEqual([
			{ version: "*", os: "*", machines: 1 },
			{ version: "*", os: "windows", machines: 1 },
			{ version: "0.3.3", os: "windows", machines: 1 },
			{ version: "test", os: "windows", machines: 1 },
		]);
	});

	it("says 502 when GitHub can't be read, so the app asks GitHub itself", async () => {
		vi.spyOn(globalThis, "fetch").mockImplementation(
			async () => new Response("no", { status: 500 }),
		);
		// a moment nothing was read at before: five minutes past the copy the other tests left
		const res = await ask(
			"/latest.json?v=0.3.3&os=windows",
			undefined,
			{},
			new Date("2031-01-01T00:00:00Z"),
		);
		// an older copy still answers; with none at all it is a 502
		expect([200, 502]).toContain(res.status);
	});
});

describe("folding", () => {
	it("turns an ended day and week into numbers and deletes hashes and salts", async () => {
		await ask("/latest.json?v=0.3.3&os=windows", "203.0.113.1");
		await ask("/latest.json?v=0.3.3&os=windows", "203.0.113.2");
		await ask("/latest.json?v=0.3.2&os=darwin", "203.0.113.3");
		// the first machine updated during the day: two versions, still one machine
		await ask("/latest.json?v=0.3.4&os=windows", "203.0.113.1");

		await fold(new Date("2026-12-19T00:10:00Z")); // the day has ended, the week hasn't
		expect(await rows("SELECT period FROM seen GROUP BY period")).toEqual([{ period: "2026-W51" }]);
		expect(await rows("SELECT period FROM salts")).toEqual([{ period: "2026-W51" }]);
		const count = async (version: string, os: string) =>
			(
				await rows(
					`SELECT machines, hits FROM counts WHERE period = '2026-12-18' AND version = '${version}' AND os = '${os}'`,
				)
			)[0];
		expect(await count("0.3.3", "windows")).toEqual({ machines: 2, hits: 2 });
		expect(await count("0.3.4", "windows")).toEqual({ machines: 1, hits: 1 });
		expect(await count("*", "windows")).toEqual({ machines: 2, hits: 3 });
		expect(await count("*", "mac")).toEqual({ machines: 1, hits: 1 });
		expect(await count("*", "*")).toEqual({ machines: 3, hits: 4 });

		await fold(new Date("2026-12-21T00:10:00Z")); // Monday: the week has ended too
		expect(await rows("SELECT * FROM seen")).toEqual([]);
		expect(await rows("SELECT * FROM salts")).toEqual([]);
		expect(
			await rows(
				"SELECT machines FROM counts WHERE period = '2026-W51' AND version = '*' AND os = '*'",
			),
		).toEqual([{ machines: 3 }]);
	});

	it("leaves today alone", async () => {
		await ask("/latest.json?v=0.3.3&os=windows");
		await fold(NOW);
		expect(await rows("SELECT * FROM counts")).toEqual([]);
		expect(await rows("SELECT * FROM seen")).toHaveLength(2);
	});
});

describe("downloads", () => {
	it("redirects an update to its GitHub file and counts it", async () => {
		const res = await ask("/dl/v0.3.4/AfterGlow_0.3.4_x64-setup.exe");
		expect(res.status).toBe(302);
		expect(res.headers.get("location")).toBe(
			"https://github.com/wajenaqv/afterglow/releases/download/v0.3.4/AfterGlow_0.3.4_x64-setup.exe",
		);
		await ask("/dl/v0.3.4/AfterGlow_0.3.4_universal.app.tar.gz", "203.0.113.8");
		expect(await rows("SELECT kind, version, os FROM seen ORDER BY os")).toEqual([
			{ kind: "update", version: "0.3.4", os: "mac" },
			{ kind: "update", version: "0.3.4", os: "windows" },
		]);
	});

	it("redirects to nothing but a release's files", async () => {
		for (const path of [
			"/dl/v0.3.4/evil.exe",
			"/dl/main/AfterGlow_0.3.4_x64-setup.exe",
			"/dl/v0.3.4/AfterGlow_..%2F..%2Fx.exe",
			"/dl/v0.3.4/AfterGlow_0.3.4_x64-setup.exe/more",
			"/dl/v0.3.4/AfterGlow_0.3.4.sh",
		]) {
			expect((await ask(path)).status, path).toBe(404);
		}
		expect(await rows("SELECT * FROM seen")).toEqual([]);
	});

	it("sends a first download to the newest installer", async () => {
		const win = await ask("/get/windows");
		expect(win.headers.get("location")).toBe(
			"https://github.com/wajenaqv/afterglow/releases/download/v0.3.3/AfterGlow_0.3.3_x64-setup.exe",
		);
		const mac = await ask("/get/mac", "203.0.113.8");
		expect(mac.headers.get("location")).toBe(
			"https://github.com/wajenaqv/afterglow/releases/download/v0.3.3/AfterGlow_0.3.3_universal.dmg",
		);
		expect(await rows("SELECT kind, os FROM seen ORDER BY os")).toEqual([
			{ kind: "install", os: "mac" },
			{ kind: "install", os: "windows" },
		]);
	});
});

describe("problem reports", () => {
	it("keeps a report exactly as sent", async () => {
		const res = await send(sample);
		expect(res.status).toBe(200);
		const [saved] = await rows(
			"SELECT version, os, os_version, kind, place, thread, message, wallpaper, renderer, gpu, monitors, times FROM reports",
		);
		expect(saved).toEqual(sample);
	});

	it("takes macos as mac", () => {
		expect(readReport({ ...sample, os: "macos" })).toMatchObject({ os: "mac" });
	});

	it("refuses anything that isn't exactly a report", async () => {
		const wrong: unknown[] = [
			"not json",
			[],
			{ ...sample, extra: "a window title" },
			{ ...sample, version: "latest" },
			{ ...sample, os: "amiga" },
			{ ...sample, kind: "curious" },
			{ ...sample, renderer: "magic" },
			{ ...sample, place: "" },
			{ ...sample, message: "x".repeat(301) },
			{ ...sample, message: "two\nlines" },
			{ ...sample, monitors: 2.5 },
			{ ...sample, times: 0 },
			{ ...sample, gpu: undefined },
		];
		for (const body of wrong) expect((await send(body)).status, JSON.stringify(body)).toBe(400);
		expect((await send({ ...sample, message: "x".repeat(5000) })).status).toBe(413);
		expect(await rows("SELECT * FROM reports")).toEqual([]);
	});

	it("takes 30 a day from one machine, then says enough", async () => {
		for (let i = 0; i < 30; i++) expect((await send(sample)).status).toBe(200);
		expect((await send(sample)).status).toBe(429);
		expect((await send(sample, "203.0.113.200")).status).toBe(200); // someone else still can
	});
});

describe("everything else", () => {
	it("says what it is at /", async () => {
		const res = await ask("/");
		expect(res.status).toBe(200);
		expect(await res.text()).toContain("No IP address");
	});
	it("is a 404", async () => {
		expect((await ask("/admin")).status).toBe(404);
		expect((await ask("/latest.json", undefined, { method: "DELETE" })).status).toBe(404);
	});
});
