# Contributing

Bug reports and focused pull requests are welcome.

## Reporting a problem

In the launcher, open **Files**, press **Save report**, and attach the zip to an issue. Look through it first. Search the
open issues before you file a new one.

## Pull requests

1. One fix or feature per pull request, with the reason for it.
2. Say what you tested: in the game (graphics card, driver, Windows version) or with unit tests only.
3. For a speed change, give numbers from before and after, measured on the same PC.
4. Say whether players have to prepare their shaders again. Any change in `crates/victyx-shader/` does that, comments
   included, and so can changes in `shaders/`.
5. Add a test for the case you fix.
6. Keep files under `linux/` with LF line endings.
7. Never add game files, dumps, programs, DLLs, keys or links to pirated copies.

By contributing you agree to GPL-3.0-or-later.

## Building and testing

[VICTYX.md](VICTYX.md#building-from-source) has the build. The tests:

```powershell
cargo +1.98.1-x86_64-pc-windows-msvc test --workspace
```

Where things are: [docs/architecture.md](docs/architecture.md).

## Mods

VIctyx runs the game from your own files. Requests for game content, and anything that carries the game's files, will be
closed.
