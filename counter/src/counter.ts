// What the counter does with each request. AfterGlow has no telemetry of its
// own: this counts the requests it makes anyway (the daily update check, an
// update's download, a first download) by version and system, and takes the
// problem reports people choose to send. What is kept is in
// migrations/0001_init.sql; no IP address is ever written down.
//
//   GET  /latest.json?v=0.3.3&os=windows&arch=x86_64   the update check
//   GET  /dl/v0.3.4/AfterGlow_0.3.4_x64-setup.exe      an update's download
//   GET  /get/windows   /get/mac                       a first download
//   POST /report                                       one problem report
import { env } from "cloudflare:workers";

const REPO = "https://github.com/wajenaqv/afterglow";
const LATEST = `${REPO}/releases/latest/download/latest.json`;
const VERSION = /^\d{1,3}\.\d{1,3}\.\d{1,3}$/;
const TAG = /^v\d{1,3}\.\d{1,3}\.\d{1,3}$/;
/** The files a release has: nothing else is ever redirected to */
const FILE = /^AfterGlow_[0-9A-Za-z._-]{1,60}\.(exe|dmg|tar\.gz)$/;
const REPORT_BYTES = 4096;
/** Reports a day from one machine, and from everybody */
const REPORTS_EACH = 30;
const REPORTS_ALL = 500;

type Kind = "check" | "update" | "install";
/** Work that goes on after the answer has been sent */
type Later = (work: Promise<unknown>) => void;

// ---- time -------------------------------------------------------------------

/** "2026-12-18" (UTC) */
export function day(now: Date): string {
	return now.toISOString().slice(0, 10);
}

/** The ISO week, "2026-W51": weeks start on Monday and belong to the year their Thursday is in */
export function week(now: Date): string {
	const d = new Date(Date.UTC(now.getUTCFullYear(), now.getUTCMonth(), now.getUTCDate()));
	const weekday = d.getUTCDay() || 7; // Monday 1 .. Sunday 7
	d.setUTCDate(d.getUTCDate() + 4 - weekday); // this week's Thursday
	const firstOfYear = Date.UTC(d.getUTCFullYear(), 0, 1);
	const n = Math.ceil(((d.getTime() - firstOfYear) / 86_400_000 + 1) / 7);
	return `${d.getUTCFullYear()}-W${String(n).padStart(2, "0")}`;
}

const isWeek = (period: string) => period.includes("W");
/** A day before today, or a week before this one */
function ended(period: string, now: Date): boolean {
	return isWeek(period) ? period < week(now) : period < day(now);
}

// ---- counting ---------------------------------------------------------------

/** The names the app and the updater use for a system, as ours */
function system(name: string | null): string {
	const n = (name ?? "").toLowerCase();
	if (n === "windows") return "windows";
	if (n === "darwin" || n === "macos" || n === "mac") return "mac";
	if (n === "linux") return "linux";
	return "";
}

/** Versions below 0.1.0 were never released: test copies use them */
function filed(version: string): string {
	return version.startsWith("0.0.") ? "test" : version;
}

/**
 * The period's salt. It lives only in the database (never in memory between
 * requests), so deleting its row is all it takes to forget it.
 */
async function saltOf(period: string): Promise<string> {
	const read = () =>
		env.DB.prepare("SELECT salt FROM salts WHERE period = ?")
			.bind(period)
			.first<{ salt: string }>();
	const known = await read();
	if (known) return known.salt;
	// the period's first request makes it; if two arrive together, both read the one that was stored
	const fresh = crypto.randomUUID() + crypto.randomUUID();
	await env.DB.prepare("INSERT OR IGNORE INTO salts (period, salt) VALUES (?, ?)")
		.bind(period, fresh)
		.run();
	return (await read())?.salt ?? fresh;
}

/** A machine's name for one period: 32 hex characters that mean nothing once the salt is deleted */
async function hashOf(period: string, ip: string): Promise<string> {
	const bytes = await crypto.subtle.digest(
		"SHA-256",
		new TextEncoder().encode(`${await saltOf(period)}|${ip}`),
	);
	return [...new Uint8Array(bytes)]
		.slice(0, 16)
		.map((b) => b.toString(16).padStart(2, "0"))
		.join("");
}

/** One request seen. A check counts for its day and its week, a download for its day. */
async function count(
	kind: Kind,
	version: string,
	os: string,
	ip: string,
	now: Date,
): Promise<void> {
	const periods = kind === "check" ? [day(now), week(now)] : [day(now)];
	for (const period of periods) {
		await env.DB.prepare(
			`INSERT INTO seen (period, kind, version, hash, os, hits) VALUES (?, ?, ?, ?, ?, 1)
			 ON CONFLICT (period, kind, version, os, hash) DO UPDATE SET hits = hits + 1`,
		)
			.bind(period, kind, filed(version), await hashOf(period, ip), os)
			.run();
	}
}

/**
 * Once a day (index.ts `scheduled`): every period that has ended becomes plain
 * numbers in `counts`, and its hashes and its salt are deleted.
 */
export async function fold(now: Date): Promise<void> {
	const db = env.DB;
	const seen = await db.prepare("SELECT DISTINCT period FROM seen").all<{ period: string }>();
	for (const { period } of seen.results.filter((r) => ended(r.period, now))) {
		const into = "INSERT OR REPLACE INTO counts (period, kind, version, os, machines, hits)";
		await db.batch([
			db
				.prepare(
					`${into} SELECT period, kind, version, os, COUNT(*), SUM(hits) FROM seen WHERE period = ? GROUP BY kind, version, os`,
				)
				.bind(period),
			db
				.prepare(
					`${into} SELECT period, kind, '*', os, COUNT(DISTINCT hash), SUM(hits) FROM seen WHERE period = ? AND version != 'test' GROUP BY kind, os`,
				)
				.bind(period),
			db
				.prepare(
					`${into} SELECT period, kind, '*', '*', COUNT(DISTINCT os || hash), SUM(hits) FROM seen WHERE period = ? AND version != 'test' GROUP BY kind`,
				)
				.bind(period),
			db.prepare("DELETE FROM seen WHERE period = ?").bind(period),
		]);
	}
	const kept = await db.prepare("SELECT period FROM salts").all<{ period: string }>();
	for (const { period } of kept.results.filter((r) => ended(r.period, now))) {
		await db.prepare("DELETE FROM salts WHERE period = ?").bind(period).run();
	}
	await db.prepare("DELETE FROM report_limits WHERE day < ?").bind(day(now)).run();
}

// ---- the newest release -----------------------------------------------------

let newest: { at: number; text: string; version: string } | null = null;

/** GitHub's latest.json, asked for at most every five minutes. An older copy beats none. */
async function latest(now: Date): Promise<{ text: string; version: string } | null> {
	if (newest && now.getTime() - newest.at < 5 * 60_000) return newest;
	try {
		const res = await fetch(LATEST, { headers: { "user-agent": "afterglow-counter" } });
		if (res.ok) {
			const text = await res.text();
			const found = (JSON.parse(text) as { version?: unknown }).version;
			const version = typeof found === "string" ? found : "";
			if (VERSION.test(version)) newest = { at: now.getTime(), text, version };
		}
	} catch {
		// GitHub unreachable or its answer unreadable: keep what we had
	}
	return newest;
}

// ---- problem reports --------------------------------------------------------

/** Everything a report holds, and the most each part may be */
type Report = {
	version: string;
	os: string;
	os_version: string;
	kind: string;
	place: string;
	thread: string;
	message: string;
	wallpaper: string;
	renderer: string;
	gpu: string;
	monitors: number;
	times: number;
};
const TEXTS: Array<[keyof Report, number]> = [
	["os_version", 40],
	["place", 120],
	["thread", 60],
	["message", 300],
	["wallpaper", 40],
	["gpu", 80],
];

/** No line breaks or other control characters */
function printable(s: string): boolean {
	for (let i = 0; i < s.length; i++) {
		const c = s.charCodeAt(i);
		if (c < 32 || c === 127) return false;
	}
	return true;
}

/** The report in `data`, or why it isn't one. Anything unexpected is refused, not trimmed. */
export function readReport(data: unknown): Report | string {
	if (typeof data !== "object" || data === null || Array.isArray(data)) return "not a report";
	const d = data as Record<string, unknown>;
	const names = [
		"version",
		"os",
		"os_version",
		"kind",
		"place",
		"thread",
		"message",
		"wallpaper",
		"renderer",
		"gpu",
		"monitors",
		"times",
	];
	const extra = Object.keys(d).find((k) => !names.includes(k));
	if (extra) return `a report has no "${extra}"`;
	if (typeof d.version !== "string" || !VERSION.test(d.version)) return "version";
	const os = system(typeof d.os === "string" ? d.os : null);
	if (!os) return "os";
	if (d.kind !== "fatal" && d.kind !== "recovered" && d.kind !== "error") return "kind";
	if (d.renderer !== "gpu" && d.renderer !== "cpu" && d.renderer !== "") return "renderer";
	for (const [name, most] of TEXTS) {
		const v = d[name];
		if (typeof v !== "string" || v.length > most || !printable(v)) return name;
	}
	if (d.place === "") return "place";
	const whole = (v: unknown, from: number, to: number) =>
		typeof v === "number" && Number.isInteger(v) && v >= from && v <= to;
	if (!whole(d.monitors, 0, 16)) return "monitors";
	if (!whole(d.times, 1, 9999)) return "times";
	return {
		version: filed(d.version),
		os,
		os_version: d.os_version as string,
		kind: d.kind,
		place: d.place as string,
		thread: d.thread as string,
		message: d.message as string,
		wallpaper: d.wallpaper as string,
		renderer: d.renderer,
		gpu: d.gpu as string,
		monitors: d.monitors as number,
		times: d.times as number,
	};
}

async function report(request: Request, ip: string, now: Date): Promise<Response> {
	const raw = await request.text();
	if (new TextEncoder().encode(raw).length > REPORT_BYTES)
		return say("a report is at most 4 KB", 413);
	let data: unknown;
	try {
		data = JSON.parse(raw);
	} catch {
		return say("a report is JSON", 400);
	}
	const r = readReport(data);
	if (typeof r === "string") return say(`not a report: ${r}`, 400);

	const today = day(now);
	const hash = await hashOf(today, ip);
	const mine = await env.DB.prepare("SELECT n FROM report_limits WHERE day = ? AND hash = ?")
		.bind(today, hash)
		.first<{ n: number }>();
	const all = await env.DB.prepare("SELECT COUNT(*) AS n FROM reports WHERE day = ?")
		.bind(today)
		.first<{ n: number }>();
	if ((mine?.n ?? 0) >= REPORTS_EACH || (all?.n ?? 0) >= REPORTS_ALL)
		return say("enough reports for today, thank you", 429);

	await env.DB.batch([
		env.DB.prepare(
			`INSERT INTO reports (at, day, version, os, os_version, kind, place, thread, message, wallpaper, renderer, gpu, monitors, times)
			 VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)`,
		).bind(
			now.toISOString(),
			today,
			r.version,
			r.os,
			r.os_version,
			r.kind,
			r.place,
			r.thread,
			r.message,
			r.wallpaper,
			r.renderer,
			r.gpu,
			r.monitors,
			r.times,
		),
		env.DB.prepare(
			"INSERT INTO report_limits (day, hash, n) VALUES (?, ?, 1) ON CONFLICT (day, hash) DO UPDATE SET n = n + 1",
		).bind(today, hash),
	]);
	return say("received, thank you", 200);
}

// ---- answers ----------------------------------------------------------------

function say(text: string, status: number): Response {
	return new Response(text + "\n", {
		status,
		headers: { "content-type": "text/plain; charset=utf-8", "cache-control": "no-store" },
	});
}
function go(to: string): Response {
	return new Response(null, {
		status: 302,
		headers: { location: to, "cache-control": "no-store" },
	});
}

const ABOUT = `AfterGlow's counter.

AfterGlow looks for updates here once a day. Each look is counted by version
and system (Windows or Mac); so are downloads. No IP address and no id is kept:
a machine is told apart from another by a hash made with a random salt that is
deleted when the day, or the week, has ended.

A problem report arrives here only when somebody clicks "send" in AfterGlow's
Settings, after reading it.

What is kept, and all of this code: ${REPO}/tree/main/counter
`;

/** Counting must never be what stops an answer: it runs afterwards and its failures end here */
function quietly(later: Later, work: Promise<void>) {
	later(work.catch((e) => console.error("counting failed:", e)));
}

export async function handle(request: Request, now: Date, later: Later): Promise<Response> {
	const url = new URL(request.url);
	const path = url.pathname;
	const ip = request.headers.get("cf-connecting-ip") ?? "";

	if (request.method === "POST" && path === "/report") return report(request, ip, now);
	if (request.method !== "GET" && request.method !== "HEAD") return say("not found", 404);
	if (path === "/") return say(ABOUT, 200);

	if (path === "/latest.json") {
		const v = url.searchParams.get("v") ?? "";
		const os = system(url.searchParams.get("os"));
		if (VERSION.test(v) && os) quietly(later, count("check", v, os, ip, now));
		const found = await latest(now);
		// no answer from GitHub: say so, and the app asks GitHub itself (its second address)
		if (!found) return say("the newest version can't be read right now", 502);
		// every download goes through /dl/ here, whether the file on GitHub already says so or not
		const text = found.text.replaceAll(`${REPO}/releases/download/`, `${url.origin}/dl/`);
		return new Response(text, {
			headers: { "content-type": "application/json; charset=utf-8", "cache-control": "no-store" },
		});
	}

	const dl = /^\/dl\/([^/]+)\/([^/]+)$/.exec(path);
	if (dl) {
		const [, tag, file] = dl;
		if (!TAG.test(tag) || !FILE.test(file)) return say("not found", 404);
		const os = file.endsWith(".exe") ? "windows" : "mac";
		quietly(later, count("update", tag.slice(1), os, ip, now));
		return go(`${REPO}/releases/download/${tag}/${file}`);
	}

	if (path === "/get/windows" || path === "/get/mac") {
		const os = path.slice("/get/".length);
		const found = await latest(now);
		// the install scripts then ask GitHub themselves
		if (!found) return say("the newest version can't be read right now", 502);
		const v = found.version;
		quietly(later, count("install", v, os, ip, now));
		return go(
			`${REPO}/releases/download/v${v}/AfterGlow_${v}_${os === "windows" ? "x64-setup.exe" : "universal.dmg"}`,
		);
	}

	return say("not found", 404);
}
