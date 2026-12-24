# What AfterGlow sends

AfterGlow runs on your computer and keeps what it knows there. This page lists every request it makes over the network. If the app ever sends something that isn't here, that is a bug: please [report it](https://github.com/wajenaqv/afterglow/issues).

## Always, unless you switch it off

**Looking for updates** (Settings → general → look for updates).

Half a minute after it starts, and then once a day, AfterGlow asks `afterglow-updates.heywajih.com` for the newest version. The request carries three things: the version you have, your system (`windows` or `darwin`) and its processor type. If that address doesn't answer, AfterGlow asks GitHub instead, with nothing attached.

When there is a newer version, AfterGlow downloads it through the same address, which passes the download on to the file on GitHub. The file is checked against a key built into AfterGlow before it is ever used, so a file that was changed on the way is thrown away.

**What is counted.** That address is [the counter](../counter/), a small program whose code is in this repository. It counts checks and downloads by version and system. To count a computer once a day and once a week it hashes the IP address with a random salt; when the day or week ends, the hashes and the salt are deleted and only numbers remain ("14 computers on 0.3.4, 9 on Windows"). It keeps no IP address, no id and nothing that links one week to the next. AfterGlow itself has no id to send.

Switch "look for updates" off and none of this happens.

## Only when you click send

**Problem reports** (Settings → general → problem reports).

When AfterGlow hits a problem (it stopped unexpectedly, a wallpaper stumbled and was drawn again, or something such as an update failed) it writes a short report to a file on your computer, `reports.json` beside the log. That is all it does by itself. A line at the top of the tray menu says a report is waiting; Settings shows it word for word; **send** posts exactly that text to `afterglow-updates.heywajih.com/report` and removes it from your computer, **discard** only removes it. "Never ask" keeps the tray quiet. Nothing is ever sent without the click.

A report holds these twelve things and nothing else:

| | |
|---|---|
| `version` | AfterGlow's version |
| `os`, `os_version` | `windows` or `macos`, and its version ("11 (26100)") |
| `kind` | `fatal`, `recovered` or `error` |
| `place` | where in AfterGlow's code ("src-tauri/src/host.rs:388") |
| `thread` | which of AfterGlow's threads |
| `message` | the error's own words, at most 300 characters, your home folder written as `~` |
| `wallpaper` | the wallpaper that was showing (its name in the app) |
| `renderer`, `gpu` | drawn by the graphics card or the processor, and the card's name |
| `monitors` | how many monitors |
| `times` | how often it happened before you sent it |

Nothing about your apps, messages, files or settings. (Words you typed for the words wallpaper are a setting: they stay in the settings file on your computer, and "copy details" leaves them out.) An error's message is written by the code that failed, so read it before you send: if it names something you would rather keep, discard it. At most ten reports are kept; the same problem again is counted, not kept twice.

[The counter](../counter/) stores the report with the day it arrived. To turn away floods it counts reports per day against a salted hash of the IP address, deleted when the day ends, like the update counts.

## Only for what you connect

Each of these happens only after you connect that account in Settings → apps, goes straight from your computer to that service, and stops when you disconnect.

| You connected | AfterGlow asks | For |
|---|---|---|
| Google | Google's Gmail and Calendar addresses | how many unread, your next meetings (if a corner shows the calendar) |
| Microsoft | Microsoft Graph | the same for Outlook |
| Spotify | Spotify's Web API | what is playing, its cover, play and pause |
| Steam | Steam's Web API | which friends are online or in a game |

Sign-in tokens stay in your system's keychain. AfterGlow never sends these services' answers anywhere else.

## Never

- What a message, notification or email says, or who sent it.
- Which apps you use, which wallpaper you picked, or any setting.
- Anything from your files, your screen or your keyboard.
- An id for you or your computer.
- A problem report you didn't send yourself.

## The install lines

The lines on the download page (`install.sh`, `install.ps1`) download the installer through the counter's `/get/mac` or `/get/windows`, which counts one first download by version and system, the same way, and passes it on to GitHub.

## Everything else stays on your computer

The local endpoint (`127.0.0.1:47811`) listens on your own computer only. The log (Settings → general → open the log) is a file on your disk that nothing uploads. So is `reports.json`, until you click send.
