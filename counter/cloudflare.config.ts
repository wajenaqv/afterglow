// AfterGlow's counter: a public Worker at afterglow-updates.heywajih.com that
// counts update checks and downloads by version and system, and takes the
// problem reports people choose to send (src/counter.ts). Its numbers are read
// by the owner's private dashboard. workers.dev and preview addresses are off:
// installed copies only ever know the one address.
import { bindings, defineConfig, triggers } from "cf/config";
import * as entrypoint from "./src/index.ts" with { type: "cf-worker" };

export default defineConfig({
	worker: {
		name: "afterglow-counter",
		compatibilityDate: "2026-11-27",
		entrypoint,
		domains: ["afterglow-updates.heywajih.com"],
		workersDev: false,
		previewUrls: false,
		// ten past midnight UTC: yesterday (and on Mondays last week) becomes plain numbers
		triggers: [triggers.scheduled({ schedule: "10 0 * * *" })],
		env: {
			DB: bindings.d1({ id: "05ddabc3-d6da-4ffc-90ad-b22f53c9157a" }),
		},
	},
});
