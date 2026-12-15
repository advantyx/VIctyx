# Recommended settings for your PC

With the launcher, take the preset marked **For this PC** and you are done. This page is about the second helper, inside the
engine: it looks at your PC and proposes settings that players with the same kind of hardware reported as working best.
**It never changes anything by itself**: you see every line (current value, proposed value, reason) and choose.

These are reports from players of the engine VIctyx is built on, made before VIctyx's own changes. VIctyx itself has only
been tested on a Radeon RX 7900 XTX (Ryzen 7 9800X3D, 32 GB of RAM, Windows 10).

## How you are asked

- **First start of a new install** (no `settings.ini` yet): once the game takes input, a panel shows *Recommended settings for this PC* with your card, its memory, system memory, processor threads, Windows version and display, then the lines that would change and three buttons: **Apply**, **Not now**, **Never ask**. The cursor starts on *Not now*; Esc / B is *Not now* too. The panel stays away when nothing would change.
  - *Apply* writes the lines, exactly as if you had set each row in F10.
  - *Not now* changes nothing and asks again at the next start.
  - *Never ask* changes nothing and is remembered (`recommend_prompt = never` in `menu_style.ini` beside `settings.ini`). Writing that line yourself before the first start turns the question off.
- **Any time:** F10 > **Display** > **Recommend settings for my PC** (in the classic menu style, at the end of the Picture page). It shows the same review with **Apply** and **Cancel**.
- **Command line:** `victyx-engine.exe recommend [<game exe or folder>]` prints the proposal with the source of each line and changes nothing; `victyx-engine.exe recommend --apply` writes it. Set `VICTYX_DATA_DIR` to the `data` folder inside your data folder first, so that it reads the settings you play with.

**What the launcher sets, this cannot change.** The launcher always sets the console profile and frame generation, and it sets the render size, window size, texture quality and streaming budget when they are not on automatic. Such a line is shown as fixed and left alone: change it in the launcher, under **Main** or **Advanced**. The same goes for anything you set with an environment variable or on the command line.

Only options you can see in F10 are proposed. Everything outside VIctyx (the NVIDIA driver's shader heap, OptiScaler, Lossless Scaling, the Windows page file) is **advice text**, never an action.

## What is detected

| What | How | Used for |
|---|---|---|
| Graphics card, vendor | DXGI, the high-performance adapter VIctyx itself picks | family (RTX 20/30/40/50, RX 6000/7000/9000, Arc A/B) |
| Card memory | the adapter's dedicated memory | tier: under 6, 6, 8, 10–12, 16+ GB |
| System memory, logical processors | Windows | advice at 16 GB or less, 8 threads or fewer |
| Windows 10 / 11, Wine/Proton, Steam Deck | build number, Wine's `ntdll`, `SteamDeck=1` | shown; Steam Deck gets no proposal |
| Display size, refresh rate, HDR | DXGI output, current display mode | 1440p output only on a 16:9 display of 1440p or more; refresh and HDR are shown, no setting follows from them |

## The table

The players' reports had the game at about 20 to 30 frames a second on every card, held back by the processor, with upscaler mode and output size hardly changing the frame rate. So the table picks those two for picture quality and card memory, not speed. **On the PC VIctyx was tested on this is different:** the graphics card is the limit at 1440p and above, and a smaller render size does raise the frame rate. If the F9 panel names the GPU as the bottleneck, lower **Render size** instead of following the upscaler column.

Confidence: **high** = 6 or more independent reports, or measurements made on that engine; **medium** = 3 to 5; **low** = 1 or 2, or carried over from the neighboring class.

| Card memory | Console profile | Output size | Upscaler mode | Texture detail | Frame generation | Streaming budget | Shader heap (NVIDIA, advice) |
|---|---|---|---|---|---|---|---|
| **under 6 GB / 6 GB** (RTX 2060, 3060 laptop) | Series S, *low* | 4K → 1080p | left as it is | 2 levels down, *low* | left as it is | default, *high* | 1024 |
| **8 GB** (RTX 3060 Ti, 3070, 4060, 5060, RX 6600, 9060 XT 8 GB) | Series S, *high*; Series X gave 2 to 12 fps | 4K → 1080p, *medium* | balanced, *high* | 1 level down, *high* | left as it is (2 reports of a lower base rate with it) | default, *high* | 1024, *high* |
| **10–12 GB** (RTX 3080, 3080 Ti, 3060 12 GB, 4070, RX 6700 XT) | Series S, *medium* (2 ran Series X on an RTX 4070) | 1440p on a 16:9 1440p+ display, *high* | quality, *high* | left as it is | 2x on RTX 40/50 and Radeon, if not set, *medium* | default if above half the card | 1024 under 11 GB, else 2048, *low* |
| **16 GB and more** (RTX 4070 Ti Super, 4080, 4090, 5070 Ti, 5080, RX 7800 XT, 9070 XT) | left as it is (reports split) | 1440p on a 16:9 1440p+ display (4K you chose on a 4K display is kept) | quality, *high* | left as it is | 2x on RTX 40/50 and Radeon, if not set, *medium* | default if above half the card | 2048, *low* |

The shader heap is only mentioned while it is below 1024 MB.

Rows that are the same for every class:

| Setting | Proposal | Why |
|---|---|---|
| Frame-rate cap | none | reports split between 30 and 60 |
| Motion blur | none | preference |
| Reflex | none (on by default) | disputed |
| VRAM limit (`card_budget`) | default, if set above the card's memory | a limit above the card's memory limits nothing |
| Global illumination | high, only if set to *ultra* on an RX 9000 | triangle artifacts on cars, *low*, 1 source |
| Frame generator | none (the default picks DLSS where the card has it, else FSR) | |
| RTX 20 / 30 | no frame generation proposed | no DLSS frame generation of their own; reports of the built-in 2x at a base under 25 are poor |

### Never proposed

- **A streaming budget of your own.** On 8 GB cards the players' values run from 2000 to 4500 MB and contradict each other. Too high fills the card and the frame rate collapses; too low starves streaming (stuck menus, roads and faces missing, crashes). At default, a card under 10 GB gets its memory less 4 GB, but at least 2400 MB (2800 MB on an 8 GB card); larger cards keep the game's own budget.
- **OptiScaler on Radeon.** Players report lost-device crashes right after loading, and black flicker when it runs beside VIctyx's own frame generation. VIctyx mentions it as a warning only.
- **OptiScaler, Lossless Scaling, DLSS presets forced from outside.** Not shipped with VIctyx, so never part of a proposal.
- **Series X or 4K on 12 GB or less**, **ultra-performance upscaling** (blue shoreline artifacts reported), **1 screen-space sample** (blocky sun shadows reported).

### Cards without a proposal

| Card | What you get |
|---|---|
| GTX and other NVIDIA cards without ray tracing, Radeon before the RX 6000 | advice only: VIctyx does not start on them by default. [Troubleshooting](troubleshooting-and-crashes.md) has which can be tried |
| Intel Arc A-series | advice only: lacks a DirectX 12 feature VIctyx needs |
| Intel Arc B-series | the row for its memory; untested, no reports |
| A processor's own graphics picked instead of the card | advice: set `victyx-engine.exe` to *High performance* in Windows graphics settings |
| Steam Deck | advice only: no reports |
| Linux / Proton | the same rows as Windows; untested |

## Sources

The table rests on what players wrote up in the **settings-by-spec** forum of the LarpCity community, the project whose
engine VIctyx is built on. Thank you to everyone who measured and posted there.

If your card is missing or a row is wrong for you, open an issue with your card, settings and frame rates: a row changes
when independent reports agree.
