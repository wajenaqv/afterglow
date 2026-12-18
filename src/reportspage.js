// Settings → general → problem reports (reports.rs: reports_state,
// send_reports, discard_reports, set_reports). When AfterGlow hits a problem
// it keeps a short report on this computer. This section shows each one word
// for word, as it would be sent, with send and discard. Nothing is sent
// without the click on send. "never ask" only keeps the tray menu quiet:
// reports are still kept here, and still only sent by hand.

const $ = (sel, root = document) => root.querySelector(sel);
const $$ = (sel, root = document) => [...root.querySelectorAll(sel)];

/** What each kind means, for the line under the title */
const KIND = {
  fatal: "AfterGlow stopped unexpectedly",
  recovered: "a wallpaper stumbled and was drawn again",
  error: "something failed and AfterGlow carried on",
};

const plural = (n, one, many = `${one}s`) => `${n} ${n === 1 ? one : many}`;
const esc = (s) => String(s).replace(/[&<>]/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;" })[c]);
/** One report's text: exactly the names and values that would be posted */
const textOf = (r) => `<pre class="rp-text">${esc(JSON.stringify(r, null, 2))}</pre>`;

export function startReports({ invoke }) {
  const status = $("#rp-status");
  let state = { ask: "ask", reports: [], to: "afterglow-updates.heywajih.com" };
  let phase = "idle"; // idle, sending, sent, failed
  let note = ""; // what the last click did, shown until something changes
  let drawn = ""; // the reports last drawn, so an open one isn't closed by a refresh

  function paint() {
    const n = state.reports.length;
    const times = state.reports.reduce((a, r) => a + r.times, 0);
    const asking = state.ask !== "never";
    const them = n === 1 ? "it" : "them";
    let mark = "off";
    let title;
    let sub = "";
    if (phase === "sending") {
      mark = "on";
      title = `sending ${plural(n, "report")}…`;
      sub = `to ${state.to}`;
    } else if (phase === "failed" && n) {
      mark = "warn";
      title = "couldn't send: kept for later";
      sub = `${note} ${n === 1 ? "The report is" : `All ${n} reports are`} still here; try again whenever.`;
    } else if (!n) {
      title = phase === "sent" ? "sent. thank you" : asking ? "nothing to report" : "not asking";
      sub = note || (asking ? "No problems kept on this computer." : "The tray stays quiet. Nothing is kept right now.");
    } else if (!asking) {
      title = `${plural(n, "report")} kept, not asking`;
      sub = `The tray stays quiet. You can still read ${them} below and send or discard ${them}.`;
    } else {
      mark = "on";
      title = `${plural(n, "report")} waiting`;
      const what = KIND[state.reports[0].kind] ?? "";
      sub = n === 1 ? `${what[0]?.toUpperCase() ?? ""}${what.slice(1)}. Read it below, then send or discard.` : `${n >= 10 ? "The most AfterGlow keeps. " : ""}${times} times in all (a repeat is counted, not kept twice). Open any to read it.`;
    }
    status.dataset.state = mark;
    $("#rp-title").textContent = title;
    $("#rp-sub").textContent = sub;
    const busy = phase === "sending";
    $("#rp-acts").hidden = !n;
    $("#rp-send").disabled = $("#rp-discard").disabled = busy;
    $("#rp-send").textContent = phase === "failed" ? "try again" : n > 1 ? "send all" : "send";
    $("#rp-discard").textContent = n > 1 ? "discard all" : "discard";

    $("#rp-box").hidden = $("#rp-where").hidden = !n;
    $("#rp-to").textContent = state.to;
    $("#rp-cap").textContent = n === 1 ? "what would be sent, word for word" : `what would be sent, word for word: ${n} reports, each on its own`;
    $("#rp-open").hidden = n < 2;
    const now = JSON.stringify(state.reports);
    if (now !== drawn) {
      drawn = now;
      $("#rp-open").textContent = "open all";
      $("#rp-items").innerHTML =
        n === 1
          ? textOf(state.reports[0])
          : state.reports.map((r, i) => `<details class="rp-item"${i ? "" : " open"}><summary><span class="tw"></span><span class="kind">${esc(r.kind)}</span><span class="where">${esc(r.place)}</span><span class="times">${r.times === 1 ? "once" : `${r.times} times`}</span></summary>${textOf(r)}</details>`).join("");
    }

    for (const b of $$("#rp-ask button")) b.setAttribute("aria-pressed", String(b.dataset.v === state.ask));
    $("#rp-ask-hint").textContent = asking
      ? "Ask me: a line at the top of the tray menu while a report waits, and this section. Never a popup."
      : "Never ask: no line in the tray menu. Reports are still kept here, at most 10, in case you want to send one; nothing leaves this computer.";
  }

  /** What's kept now (reports.rs), unless a send is under way */
  async function load() {
    if (phase === "sending") return;
    const s = await invoke("reports_state").catch(() => null);
    if (!s || phase === "sending") return;
    // something new arrived: the last click's words no longer describe it
    if (s.reports.length && (phase === "sent" || (phase === "idle" && note))) {
      phase = "idle";
      note = "";
    }
    state = s;
    paint();
  }

  $("#rp-send").addEventListener("click", async () => {
    const n = state.reports.length;
    if (!n || phase === "sending") return;
    phase = "sending";
    paint();
    try {
      const sent = await invoke("send_reports");
      phase = "sent";
      note = `${plural(sent, "report")} sent and removed from this computer.`;
    } catch (e) {
      phase = "failed";
      note = `${String(e)[0].toUpperCase()}${String(e).slice(1)}.`;
    }
    const s = await invoke("reports_state").catch(() => null);
    if (s) state = s;
    // (some sent before one failed, and none are left: that is "sent")
    if (phase === "failed" && !state.reports.length) phase = "idle";
    paint();
  });

  $("#rp-discard").addEventListener("click", async () => {
    if (phase === "sending") return;
    const n = await invoke("discard_reports").catch(() => null);
    if (n === null) return;
    phase = "idle";
    note = `${plural(n, "report")} discarded. Nothing was sent.`;
    state = { ...state, reports: [] };
    paint();
  });

  $("#rp-ask").addEventListener("click", async (e) => {
    const ask = e.target.closest("button")?.dataset.v;
    if (!ask || ask === state.ask) return;
    const before = state.ask;
    state = { ...state, ask };
    paint();
    try {
      await invoke("set_reports", { ask });
    } catch {
      state = { ...state, ask: before };
      paint();
    }
  });

  $("#rp-open").addEventListener("click", (e) => {
    const all = $$("#rp-items details");
    const open = all.some((d) => !d.open);
    for (const d of all) d.open = open;
    e.currentTarget.textContent = open ? "close all" : "open all";
  });

  paint();
  load();
  // a report can arrive while the page is open (a wallpaper stumbling)
  setInterval(() => !$("#page-general").hidden && load(), 2000);
  document.addEventListener("page-shown", () => !$("#page-general").hidden && load());
}
