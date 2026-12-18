-- The counter's database. Two kinds of tables: what lives a week at most (salts,
-- seen, report_limits) and what stays (counts, reports). Nothing here holds an
-- IP address, an install id or anything else that names a computer for longer
-- than a week.

-- One random salt per day ("2026-12-18") and per week ("2026-W51"), made on the
-- first request of that period and deleted when it has ended.
CREATE TABLE salts (
	period TEXT PRIMARY KEY,
	salt TEXT NOT NULL
);

-- One row per machine per period: hash = SHA-256(the period's salt + the IP),
-- which can't be turned back into the IP once the salt is gone. A Mac and a
-- PC behind one router share an IP, so the system is part of what a machine
-- is. Folded into `counts` and deleted when the period has ended.
--   kind: check (the daily update check), update (an update's download),
--         install (a first download from the site or an install script)
CREATE TABLE seen (
	period TEXT NOT NULL,
	kind TEXT NOT NULL,
	version TEXT NOT NULL,
	hash TEXT NOT NULL,
	os TEXT NOT NULL,
	hits INTEGER NOT NULL DEFAULT 1,
	PRIMARY KEY (period, kind, version, os, hash)
);

-- What stays of an ended period: plain numbers. version '*' is every version
-- together, os '*' every system together (a machine that updated during the
-- day is in two version rows but once in the '*' row).
CREATE TABLE counts (
	period TEXT NOT NULL,
	kind TEXT NOT NULL,
	version TEXT NOT NULL,
	os TEXT NOT NULL,
	machines INTEGER NOT NULL,
	hits INTEGER NOT NULL,
	PRIMARY KEY (period, kind, version, os)
);

-- A problem report somebody chose to send (Settings -> general -> problem
-- reports). These columns are everything a report holds.
CREATE TABLE reports (
	id INTEGER PRIMARY KEY AUTOINCREMENT,
	at TEXT NOT NULL,
	day TEXT NOT NULL,
	version TEXT NOT NULL,
	os TEXT NOT NULL,
	os_version TEXT NOT NULL,
	kind TEXT NOT NULL,
	place TEXT NOT NULL,
	thread TEXT NOT NULL,
	message TEXT NOT NULL,
	wallpaper TEXT NOT NULL,
	renderer TEXT NOT NULL,
	gpu TEXT NOT NULL,
	monitors INTEGER NOT NULL,
	times INTEGER NOT NULL
);
CREATE INDEX reports_by_place ON reports (kind, place);

-- How many reports one machine sent today (the day's hash again), so nobody
-- can fill the table. Deleted the next day.
CREATE TABLE report_limits (
	day TEXT NOT NULL,
	hash TEXT NOT NULL,
	n INTEGER NOT NULL,
	PRIMARY KEY (day, hash)
);
