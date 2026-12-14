<p align="center">
  <img src="docs/images/banner.png" alt="VIctyx" width="760">
</p>

VIctyx runs an Xbox Series title natively on Windows, from your own copy of the game. It needs a DirectX 12 card, uses
the card's ray tracing hardware, and has its own launcher, performance panels and settings menu.

**No game files or assets are included.** You need game build 1.0.2.1. VIctyx is not affiliated with or endorsed by the
game's developer or publisher.

**[Download](https://github.com/advantyx/VIctyx/releases)** · [Install and play](VICTYX.md) ·
[Troubleshooting](docs/troubleshooting-and-crashes.md) · [FAQ](docs/faq.md)

This is beta 0.2. It has been tested on one PC: Radeon RX 7900 XTX, Ryzen 7 9800X3D, 32 GB of RAM, Windows 10. NVIDIA
and Intel cards, smaller cards and Linux have not been tried with it yet, so reports from other PCs are very welcome.

<p align="center">
  <img src="docs/images/launcher.png" alt="The launcher: presets, and the settings that change the frame rate" width="49%">
  <img src="docs/images/launcher-graphics.png" alt="The launcher's Graphics page: the game's own quality settings" width="49%">
</p>

## What it has

- **Launcher:** reads your PC's parts and marks the preset that fits. All settings are in one place, with a benchmark, a
  bug report button, and one-click installs for AMD FSR, NVIDIA DLSS, Intel XeSS frame generation and
  truekeys (full keyboard and mouse controls). It can also update VIctyx, and go back to the stable version.
- **In the game:** F9 shows frame times and whether the GPU or the CPU is the bottleneck. F10 opens the settings menu,
  for mouse, keyboard or controller.
- **Engine work for Radeon:** fewer pipeline changes, native 16-bit math and fixes for lost graphics devices. The
  [engine notes](docs/victyx-engine-notes.md) have the numbers.

## Documents

| Page | What it covers |
| --- | --- |
| [Install and play](VICTYX.md) | What you need, installing, presets, keys, known issues, building |
| [Setup in detail](docs/setup-and-quickstart.md) | First start, presets by card, updating, bringing saves over |
| [Recommended settings](docs/recommended-settings.md) | What works on which hardware |
| [Controls](docs/controls-and-input.md) | Keyboard and mouse, controllers, key bindings |
| [Frame generation](docs/frame-generation.md) | Which kind works on which card |
| [Troubleshooting](docs/troubleshooting-and-crashes.md) | Errors, crashes and what to do |
| [Switches](docs/environment-variables.md) | Every `VICTYX_*` setting, for testing |
| [Releases](docs/releases.md) | What a release holds, updating, checking a download |
| [Source map](docs/architecture.md) | Where things are in the code |

## Credits and license

Most of the engine is the work of others: VIctyx is a modified LarpCity, which started from CNF's larp and
[VIctory](https://github.com/Marvisak/VIctory). Everyone is listed in [docs/credits.md](docs/credits.md).

The replacement shaders in `shaders/replace` come from LarpCity. Many were reconstructed from the game's compiled shaders
so that ray tracing can use your card's hardware.

Licensed under **GPL-3.0-or-later**: [LICENSE](LICENSE).
