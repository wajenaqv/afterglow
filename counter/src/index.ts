// The counter's Worker: requests go to counter.ts `handle`, and once a day the
// ended periods are folded into plain numbers (`fold`).
import { fold, handle } from "./counter.ts";

export default {
	fetch(request: Request, _env: unknown, ctx: ExecutionContext): Promise<Response> {
		return handle(request, new Date(), (work) => ctx.waitUntil(work));
	},
	async scheduled(): Promise<void> {
		await fold(new Date());
	},
};
