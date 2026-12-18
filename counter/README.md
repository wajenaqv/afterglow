# The counter

AfterGlow has no telemetry of its own. This small Cloudflare Worker, at `afterglow-updates.heywajih.com`, counts the requests AfterGlow makes anyway and takes the problem reports people choose to send. It is public so that anyone can read exactly what is recorded.

## What arrives here

| Request                         | Made by                                   | Recorded                                                    |
| ------------------------------- | ----------------------------------------- | ----------------------------------------------------------- |
| `GET /latest.json?v=&os=&arch=` | AfterGlow's daily update check            | version and system, once per machine per day and week       |
| `GET /dl/<tag>/<file>`          | AfterGlow downloading an update           | version and system, then a redirect to the file on GitHub   |
| `GET /get/windows`, `/get/mac`  | the download page and the install scripts | version and system, then a redirect to the newest installer |
| `POST /report`                  | AfterGlow, only when someone clicks send  | the report's twelve fields (below)                          |

`GET /` says the same in a few lines.

## What is kept

- **Numbers:** per day and per week, how many machines checked, updated or installed, by version and by system (`counts`).
- **Reports:** version, system and its version, kind (fatal, recovered, error), where in the code, thread, message, the showing wallpaper, renderer, graphics card name, monitor count, how many times it happened (`reports`).
- **Never:** an IP address, an install id, a user agent, or anything about the apps, messages or files on someone's computer.

To count a machine once, its IP is hashed with a random salt: one salt per day and one per week. When the period ends, a daily job (`fold` in [src/counter.ts](src/counter.ts)) turns the hashes into plain numbers and deletes them along with the salt, after which the hashes could not be recomputed even from the IP. The whole schema is [migrations/0001_init.sql](migrations/0001_init.sql).

## What the numbers can't tell

- People who switched update checks off are not counted.
- Two computers of the same system behind one router count as one (a Mac and a PC there count as two); a laptop on two networks in a day counts as two.
- Nothing links one week to the next, so there are no monthly unique users.

## Working on it

Needs Node (the `cf` CLI does not run under Bun).

```sh
npm install
npm test                # the rules above, as tests
npm run check           # format, lint, types
cf d1 migrations apply 05ddabc3-d6da-4ffc-90ad-b22f53c9157a --local
npm run dev             # a local copy with its own empty database
npm run deploy          # the owner only
```

Versions below 0.1.0 (test copies) are filed under the version `test`.
