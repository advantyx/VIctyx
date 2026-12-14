# Frame generation

Tick **Frame generation** under **Main** in the launcher for 2x. It works on any card with AMD's FSR (one click under **Add-ons**). This page says what else each card can do, and how to add OptiScaler and MFG Unlocker for 2x to 6x on RTX 20 and 30 cards.

With VIctyx, only a Radeon RX 7900 XTX has been tested. Everything here about NVIDIA and Intel cards comes from the code and from players of the engine VIctyx is built on.

## 1. What works without extra tools

| Card | Frame generator | Multiplier |
|---|---|---|
| RTX 50 | DLSS | 2x to 6x |
| RTX 40 | DLSS | 2x; 3x to 6x with **MFG Unlocker** on (F10 → **Frames** → *Compatibility mods*; built in, needs DLSS-G 310.1 or newer) |
| RTX 20/30, GTX | FSR, XeSS or MVFG | FSR and XeSS 2x; MVFG up to 6x |
| AMD | FSR, XeSS or MVFG | FSR and XeSS 2x; MVFG up to 6x |
| Intel Arc | XeSS, FSR or MVFG | XeSS 2x to 4x; FSR 2x; MVFG up to 6x |

- **DLSS** needs the **NVIDIA DLSS** add-on (launcher, **Add-ons**) and an RTX 40 or newer card. On RTX 20 and 30 cards NVIDIA's frame generation does not start; with no generator chosen, VIctyx uses FSR there.
- **XeSS** needs the **Intel XeSS** add-on (launcher, **Add-ons**). It runs on any DirectX 12 card that can run the game. Intel's library limits every card but its own to 2x. It brings Intel's low latency mode with it, so Reflex and Anti-Lag 2 switch off while it runs. It cannot be combined with Windows' 16-bit HDR.
- **Which generator:** F10 → **Frames** → **Frame generator**.
- **More than 2x:** the launcher always sets 2x or off, so the multiplier in F10 is fixed when you start from it. Put the one you want in the launcher under **Advanced** → **Extra settings**, for example `VICTYX_FRAME_GENERATION=4x`.
- Generated frames do not lower input delay: 5x on a card that renders 20 frames a second still answers like 20.

## 2. RTX 20/30: OptiScaler and MFG Unlocker (2x to 6x)

VIctyx gives DLSS frame generation's inputs (depth, motion vectors, camera) to NVIDIA Streamline. OptiScaler answers in NVIDIA's place and makes the frames with Intel's XeSS frame generation (XeFG), which runs on any DirectX 12 card. MFG Unlocker raises XeFG from 2x to more on cards that are not Intel's.

This method was worked out by **maraciuca** and **ProcyonVan** ([their pack](https://github.com/chelugrasu/larpcity_mfg)), who report it working on RTX 2070, 2080, 3070 and 3080 cards at 1080p. It has not been tried with VIctyx.

You need an NVIDIA RTX card, a recent driver, Windows 11 (Windows 10 is untested) and the **NVIDIA DLSS** add-on.

VIctyx does not ship these files, because their licenses do not allow it. Get each from its maker.

### Files

Close the game first. Everything goes into `bin\`, the folder of `victyx-engine.exe`.

1. **OptiScaler 0.9.5 or newer:** <https://github.com/optiscaler/OptiScaler/releases>. Copy the archive's contents into `bin\`, then rename `OptiScaler.dll` to **`dxgi.dll`**. This setup uses `dxgi.dll`, `OptiScaler.ini`, `libxess_fg.dll` and `libxell.dll`. You do not need its setup script.
2. **MFG Unlocker 1.7.3 or newer:** <https://github.com/dashdogy/MFG-Unlocker/releases>. Copy `MFGUnlocker.dll` into `bin\` and rename it to **`winmm.dll`**. It is not signed, so security software may ask about it.
3. **NVIDIA Streamline 2.14 or newer:** <https://github.com/NVIDIA-RTX/Streamline/releases>. Put `sl.interposer.dll`, `sl.common.dll`, `sl.dlss_g.dll`, `sl.reflex.dll` and `sl.pcl.dll` into **`bin\streamline\`**. Use NVIDIA's signed files: VIctyx checks the signature.

The pack also puts `nvngx_dlss.dll` beside `victyx-engine.exe`. VIctyx reads its own copy from `bin\dlss\`. Copy it beside the engine too if DLSS does not come up.

### `OptiScaler.ini`

Change these lines and leave the rest at `auto`:

```ini
[Upscalers]
Dx12Upscaler = dlss

[FrameGen]
Enabled = true
FGInput = dlssg
FGOutput = xefg

[XeFG]
; generated frames to each: 1 = 2x, 2 = 3x, 3 = 4x, 4 = 5x
InterpolationCount = 1
```

Start at 2x. Leave `[DLSS] RenderPresetOverride` at `auto` (see *Known issues*).

### In the game

1. In the launcher, set **Upscaler** to NVIDIA DLSS and tick **Frame generation**. In the game, F10 → **Frames**: set **Frame generator** to DLSS and Reflex to on.
2. Load a save. No frames are generated on the main menu and loading screens.
3. Insert opens OptiScaler's menu, with the unlocker's panel in it. The multiplier is set there or by `InterpolationCount`. With the unlocker's "follow" mode it is VIctyx's own.

VIctyx finds both tools at start and does the rest:

- MFG Unlocker in `bin\` (as `winmm.dll`), `bin\mfg\` or an `mfg\` folder beside `VIctyx.exe` is used without turning on **MFG Unlocker** in F10, and up to 6x is offered.
- With OptiScaler answering for NVIDIA's frame generation (`FGInput=dlssg` or `nukems`, `Enabled=true`), the Streamline path is picked. The log says `frame generation: Streamline backend picked for OptiScaler` and names any Streamline file that is missing.

To stop VIctyx from doing this, add one or both of these under **Extra settings**:

```text
# do not use an unlocker found in VIctyx's folder
VICTYX_MFG_UNLOCKER=0
# keep VIctyx's own frame generation path
VICTYX_FG_BACKEND=ngx
```

### Removing it

Delete from `bin\`: `dxgi.dll`, `winmm.dll`, `OptiScaler.ini`, `libxess_fg.dll`, `libxell.dll`, `libxess.dll`, `RTXMFG-*`, `RTX40MFG-*`, and `D3D12_Optiscaler\` if you added it. The game then runs as before.

## 3. Known issues

- **Surfaces shimmer or flicker after installing a pack.** Some packs' `OptiScaler.ini` force a DLSS preset (`[DLSS] RenderPresetOverride = true`, `RenderPresetForAll = 1`). Set `RenderPresetOverride = auto`. VIctyx warns about this line in the log.
- **Black, wrong or late textures, stutter.** XeFG, OptiScaler and DLSS take video memory that VIctyx's streaming budget does not know about. On an 8 GB card, stay at 2x or 3x with DLSS Balanced or Performance, and lower **Texture quality**. 16 GB of RAM is tight as well.
- **"DLSS frame generation could not start on this GPU".** This is MFG Unlocker's own message: NVIDIA's frame generation failed on an RTX 20 or 30 card. Without OptiScaler it has no other way. Add OptiScaler as above, or set **Frame generator** to FSR.
- **Nothing above 2x.** On RTX 40 cards turn on **MFG Unlocker** (F10 → **Frames**). An external unlocker is known by its file; if you edited the file, put the original back. Also check the multiplier (section 1).

## 4. AMD and Intel

FSR frame generation (2x) and MVFG (up to 6x) are built in, and XeSS is an add-on (section 1). The OptiScaler method above starts from DLSS inputs, which VIctyx has only on NVIDIA cards, so it does not work on AMD or Intel.
