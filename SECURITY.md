# Security

## Reporting a problem

Please report security problems privately, not in a public issue:
[report a vulnerability](https://github.com/wajenaqv/afterglow/security/advisories/new) (GitHub's private reporting).

Say what you found, which version and system (Windows or macOS), and how to reproduce it. AfterGlow is a hobby project with one maintainer, so replies may take a few days; you'll hear back before anything is made public.

## Supported versions

Only the latest release gets fixes. AfterGlow updates itself, so a fix reaches everyone through the normal update.

## What's worth reporting

AfterGlow runs entirely on your computer, with no server and no telemetry. Things that matter most:

- the local endpoint (`127.0.0.1:47811`): anything that lets a web page or another user send it signals, or makes it do more than draw a reaction
- in-app updates: anything that would install an update not signed by the AfterGlow release key
- accounts and connectors: tokens leaving the OS keychain, or message content or titles being stored or logged
- the Claude Code connection, which edits `~/.claude/settings.json`
