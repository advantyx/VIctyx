# Install and play

**No game files or assets are included.** You need your own copy of the game (build 1.0.2.1).

## What you need

- Windows 10 or 11 and a DirectX 12 card with ray tracing. Tested on a Radeon RX 7900 XTX (24 GB) only: NVIDIA and
  Intel cards run the same engine but have not been tried with VIctyx.
- 32 GB of RAM recommended (the game uses about 24 GB on the Series X profile, 18 GB on Series S).
- About 10 GB free on the Windows drive for the graphics driver's shader cache, before the first start.

## Install and first start

1. Run `VIctyx-Setup`, or unpack the zip anywhere outside the game folder and Program Files.
2. Start `VIctyx.exe`, point it at the game folder, pick a preset, and press **Launch**.
3. The first start compiles shaders at the title screen. That takes 15 minutes or more with every core busy;
   the screen shows progress and the time left. Later starts reach the world in about a minute.

Saves, settings and the shader cache go in `VIctyx-data` next to the VIctyx folder. **Open data folder** in the
launcher shows it.

AMD's FSR comes with VIctyx. NVIDIA's DLSS and truekeys (full keyboard and mouse controls) are one click each under
**Add-ons**, downloaded from their makers.

## Presets

| Preset | What it does | For |
| --- | --- | --- |
| Performance | FSR 3.1 from half the size | Highest frame rate; cards with 16 GB or more |
| Balanced | A higher render size | A cleaner picture for a few frames less |
| Quality | A higher render size still | The sharpest upscaled picture |
| Native | Full-size rendering | Slowest; for comparison |
| Low memory | Series S profile, 1080p | 10 to 12 GB cards, or under 24 GB of RAM |
| 8 GB card | Series S profile, lighter textures | 8 GB cards (untested on a real 8 GB card) |

The launcher marks the one that fits your PC. The tabs beside the presets hold everything else: **Main** has the
options that change the frame rate most, **Advanced** the ones that help some PCs and not others, **Picture** and
**Graphics** the settings of the F10 menu.

**Benchmark** in the launcher drives a four-minute lap of the city with your settings and shows the result
next to your earlier runs. It plays on a copy of your saves.

## In game

| Key | What it does |
| --- | --- |
| F9 | Performance panel: small, medium, large, off |
| F10 | Settings menu (mouse or pad) |
| F7 | First-person view |
| F8 | Vehicle camera auto-center: on, auto, off |
| Alt+Enter | Window or borderless full screen |

The large panel shows frame times, the 1% and 0.1% lows, how the last minute split across frame rates, and
the bottleneck: **GPU**, **CPU** or **frame cap**. If it says GPU, a smaller render size or frame generation
raises the frame rate. If it says CPU, picture settings won't help.

## Performance

Radeon RX 7900 XTX, 32 GB RAM, ray tracing on, frame generation off, driving the benchmark lap
(December 2026, FSR at Performance):

| Output | Upscaler | Average FPS |
| --- | --- | --- |
| 4K, borderless | FSR 3.1 | 49 |
| 4K, in a window | FSR 3.1 | 41 |
| 1440p, in a window | FSR 3.1 | 54 |
| 720p, in a window | FSR 3.1 | 56 |

Play borderless (**Display and controls**, on from the first start, or Alt+Enter): a window as large as the screen costs
about a sixth of the frame rate. Below 1440p the frame rate hardly rises: most of the graphics card's work is the same at
any size. On a 60 Hz screen without variable refresh, anything under 60 FPS shows as 30.

## Known issues

- On a Radeon, the first world entry after a driver update or a fresh install can lose the graphics device.
  VIctyx holds back ray tracing for the first 30 seconds of such a start and restarts the game once by itself
  if it still happens.
- NVIDIA and Intel cards, cards with less than 24 GB, Linux and other PCs have not been tried. Neither has installing on
  a PC that never had VIctyx.
- Controllers do not work while truekeys is installed, unless you change one line:
  [Controls](docs/controls-and-input.md).
- Tested with an Xbox pad and keyboard and mouse only.
- Windows may show a blue "Windows protected your PC" notice on the first start, because the program is new and
  not signed. **More info**, then **Run anyway** starts it. The release page lists each file's checksum.
- Menu help is fully translated in English only; other languages have older help text.

## Reporting a problem

In the launcher, open **Files** and press **Save report**. It puts the last log, your settings and your PC's parts
in one zip, with your name and folders taken out. Nothing is sent: look through it, then attach it to an issue.

## Building from source

```
cargo +1.98.1-x86_64-pc-windows-msvc build --release -p victyx-engine
powershell -ExecutionPolicy Bypass -File launcher\build.ps1
```

You need Rust (through rustup), Visual Studio 2022's C++ build tools and the Windows SDK. The engine also needs
Microsoft's DirectX 12 runtime beside it: copy `D3D12Core.dll` from `build\native\bin\x64` of the NuGet package
Microsoft.Direct3D.D3D12 1.620.2 to `target\release\D3D12`. DLSS and FSR come from the launcher's **Add-ons** tab.

`tools\release\package.ps1` makes the setup and the zip. What VIctyx changes in the engine is in the
[engine notes](docs/victyx-engine-notes.md), and who made what is in the [credits](docs/credits.md).
