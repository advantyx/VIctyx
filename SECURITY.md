# Security

## Reporting a vulnerability

Please don't open a public issue for it. Use **Report a vulnerability** on the
[Security advisories page](https://github.com/advantyx/VIctyx/security/advisories). Say which release or commit it is,
how to reproduce it, and what it allows. Don't attach game files, saves or personal data.

Fixes go into the newest release only.

## Is a download genuine?

Official files are only those attached to a release at
[github.com/advantyx/VIctyx/releases](https://github.com/advantyx/VIctyx/releases). Compare the SHA-256 before you open
one: [Verifying a download](docs/releases.md#verifying-a-download). Don't run programs or commands that someone posts in
an issue or comment.

## What VIctyx does on your PC

- It needs no Administrator rights, except for the NVIDIA shader heap button, which asks for them.
- VIctyx sends nothing anywhere. The game runs like a console without a network connection: its calls to other computers are
  refused. The launcher goes online only when you press Install under Add-ons, and downloads from the maker's own page.
  Each file is checked against a fixed SHA-256.
- With NVIDIA's frame generation on, NVIDIA's own files may connect to NVIDIA.
- It writes to its own folder, its data folder, and `%LOCALAPPDATA%\VIctyx`. The setup adds shortcuts and an entry in
  Windows' list of apps. truekeys adds files to your game folder when you install it.
