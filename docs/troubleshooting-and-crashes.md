# Troubleshooting and crashes

Look here for an error message, an exit code or a crash address. Two files tell you which:

- **The log:** `VIctyx-data\logs\last-run.log`. Each start writes it anew, so copy it before you start again. It is not written while **Show the log window** is ticked under **Files**.
- **The crash log:** `VIctyx-data\data\7952987A\crashes.log`.

**Open data folder** in the launcher opens `VIctyx-data`.

Where this page gives a `VICTYX_...` setting, put it in the launcher under **Advanced** → **Extra settings**, one `NAME=value` per line, and take it out again after the test.

VIctyx has been tested on one PC, with a Radeon RX 7900 XTX on Windows 10. What is said here about other cards and Linux comes from the code and from players of the engine VIctyx is built on.

## 1. Exit codes

| Exit code | Hex | Meaning | What to do |
|---|---|---|---|
| **`-2005270523`** | `0x887A0005` | The graphics device was removed (the card hung or its driver restarted) | Section 2A |
| **`-2005270522`** | `0x887A0006` | The graphics device hung | Section 2A |
| **`-1073741819`** | `0xC0000005` | Access violation | See what `crashes.log` names. `amdxc64.dll`: section 2B. `+0x56edab` reading `0xe`: section 2E. |
| **`-1073740791`** | `0xC0000409` | Abort | Read the last lines of the log. `(WaterTarget): no host copy of the texture; stopping`: section 2C. |
| **`-1073741515`** | `0xC0000135` | Windows could not find a DLL the engine needs | Files are missing from `bin\`. Install VIctyx again, and check that your antivirus did not remove any. |
| **`78`** | `0x4E` | VIctyx stopped: the card lacks something it needs | See *Unsupported cards* in section 4. |
| **`-2147483645`** | `0x80000003` | The game stopped itself | Look up the `+0x...` address in section 3. |
| **`-805306369`** | `0xCFFFFFFF` | A hang: the window was closed after it stopped responding | Wait 30 seconds before closing it. The game's own watchdog may then end it and leave an address (section 3). With `VICTYX_STACKS_AT_KILL=1` the log shows what every thread was waiting for. |

## Safe Mode

Safe Mode starts the game with the usual suspects turned off. Use it for a crash or hang at the start, in the menu or soon after loading, before you delete the cache.

**To use it:** put `VICTYX_SAFE_MODE=1` under **Extra settings** and choose the **Low memory** preset. Use `VICTYX_SAFE_STRICT=1` instead for the stricter form. Without the launcher, add `--safe` or `--safe-strict` to `victyx-engine.exe run`.

It never comes on by itself. After a run that crashed or was closed by force, the next log only says `the previous run did not end cleanly`.

| What it sets | Effect |
|---|---|
| `VICTYX_NO_MODS=1` | No mods. |
| `VICTYX_MFG_UNLOCKER=0`, `VICTYX_MFG_UNLOCKER_DLL=` | VIctyx does not load MFG Unlocker. A `winmm.dll` beside `victyx-engine.exe` can still be loaded by NVIDIA's driver: remove it if you suspect it. |
| `VICTYX_FRAME_GENERATION=off` | No generated frames. |
| `VICTYX_DISPLAY_MODE=windowed` | A normal window. |
| `VICTYX_PIPELINE_CACHE_DIR=<cache>\safe-pipelines` | A separate shader cache. The normal one is neither read nor changed. |
| `VICTYX_UPSCALER=off` (strict only) | The game's own upscaler. |
| `VICTYX_SHADER_REPLACE=0` (strict only) | No replacement shaders. |

It also uses the Series S profile, unless one is given at the start. The launcher always gives one, which is why you choose Low memory there.

The first Safe Mode start prepares the shaders again, because its cache is empty. Later ones reuse it.

Safe Mode keeps the DirectX runtime that comes with VIctyx. To try Windows' own, add `VICTYX_AGILITY=0`.

**When you report a crash in Safe Mode,** include the lines starting with `SAFE MODE`, say which form you used, and say whether the normal start crashes differently.

## 2. Common errors

### A. Device removed (`0x887A0005`) or hung (`0x887A0006`)

Try these first, on any card:

1. Choose a lighter preset: **Low memory** or **8 GB card**. Leave the budgets under **Advanced** as the preset sets them. A streaming budget set too low crashes too (`+0x2279daa` in section 3).
2. Lower **Texture quality** under **Main**.
3. Update the graphics driver, then delete `VIctyx-data\cache`. The shaders are prepared again at the next start.

**NVIDIA:** the driver's shader heap is often too small, and fills up soon after loading. Press the **NVIDIA shader heap** button under **Advanced**. Windows asks for Administrator rights. [Setup](setup-and-quickstart.md#nvidia-the-shader-heap) has the command for doing it by hand. Also turn on Resizable BAR in the BIOS and hardware-accelerated GPU scheduling in Windows.

**AMD:** the first time you enter the world after a fresh install or a driver update, the device can be lost. VIctyx leaves ray tracing out for the first 30 seconds of such a start, and starts the game again once if it happens anyway. On AMD cards it also translates pixel shaders in a form that does not trigger a known driver hang. The log then says `shader translation: killed pixels leave at the kill, not with their quad`.

**Intel Arc:** hangs have been reported on B570 and B580 cards, with ray tracing on and off. There is no known cure. Try **Ray tracing off**, and include both results in a report.

**To find the cause,** try one at a time, each until it crashes or clearly lasts longer than usual:

1. `VICTYX_D3D12_DRED=1` records what the card was doing. The log says `device-removed data on`, and after the crash what the card was working on. Use this in any report about a removed device.
2. `VICTYX_AGILITY=0` uses Windows' own DirectX runtime.
3. `VICTYX_BYTE_VIEWS=0` uses an older kind of buffer view.
4. `VICTYX_SHADER_REPLACE=0` uses no replacement shaders. The next start prepares some shaders again.

The log also warns when Windows' `Tdr...` settings would make a hang freeze the PC instead of ending the game.

#### Device removed with `0x887A0020` at the start screen

The graphics driver's compiler failed, usually on one of our replacement shaders. Start the game again: from the next start on, the shaders it was compiling are used in their translated form. They are listed in `replacements-left-out.txt` in the cache folder. Delete that file to try them again, for example after a driver update.

### B. `0xC0000005` naming `amdxc64.dll`

AMD's shader compiler crashed. VIctyx catches this in most cases, leaves the shader out and goes on. If it still ends the game:

1. Install the newest VIctyx and the newest AMD driver.
2. Delete `VIctyx-data\cache`.
3. If the log names the shader it was compiling, leave that one out: `VICTYX_LEAVE_OUT=<its 16-digit hash>`. Include the hash in a report.

### C. `(WaterTarget): no host copy of the texture; stopping`

The message does not prove that video memory ran out. Look further up in the log:

- **`host device: no D3D12 device; command lists will not run`:** no usable card was found. The `error` beside it and the lines before it say why. Update the driver. `host device: skipping adapter ...` alone only means that one of several cards was passed over.
- **`no host texture`:** the texture could not be made. Include that line in a report, and try:
  - **Two graphics chips:** set `victyx-engine.exe` to high performance ([setup](setup-and-quickstart.md#laptops-with-two-graphics-chips)).
  - **8 GB of video memory or less:** use the **Low memory** preset, leave the budgets at its values, lower **Texture quality**, and close browsers and overlays.
  - **Page file:** set it to **System managed size** (section 2F).

### D. `Error: no replacement shaders: none of these folders exists`

`bin\shader-replace\` is missing. Install VIctyx again, and start it with `VIctyx.exe`. For an engine you built yourself, set `VICTYX_SHADER_REPLACE` to the repository's `target\shader-replace`.

### E. Read of `0xe` at `+0x56edab`

`crashes.log` shows `victyx-image-b99f876b74d4a77f.dll+0x56edab` reading `0xe`. It has been seen on AMD and NVIDIA cards. The cause is not known. Please [report it](#5-reporting-a-problem) with the point in the game where it happened.

### F. High memory use and the page file

Windows counts the video memory VIctyx uses as part of its committed memory. So "commit" is about **RAM in use plus video memory in use**, and can pass 30 GB at 4K on a large card. That is not a leak.

When the whole PC reaches its commit limit (RAM plus page file), allocations fail and the game can crash. The `memory:` line in the log, once a minute, ends with both numbers: `process commit N MB; system commit N of N MB`.

**What to do:** press `Win+R`, run `SystemPropertiesPerformance.exe`, open **Advanced** → **Virtual memory** and choose **System managed size** on an SSD with free space. With 16 GB of RAM, have at least 16 GB of page file. Close other large programs.

If the log says `Windows commit headroom fell below 4 GiB`, the PC is close to that limit, and VIctyx keeps fewer shaders ready until there is room again. To see which program takes it, open Task Manager → **Details**, add the column **Commit size** and sort by it. After a crash, Event Viewer → **Windows Logs** → **System**, event **2004** names the largest ones.

## 3. Exit `-2147483645` (`0x80000003`): the crash address

Open `VIctyx-data\data\7952987A\crashes.log` and look at the end:

```text
VIctyx: unhandled exception 0x80000003 at victyx-image-b99f876b74d4a77f.dll+0x3e42541
```

Find the `+0x...` address below.

### `+0x3e42541` — A few seconds after the title screen

- **Cause:** the game folder has no `data\ttdb\graphics\ttdb_graphics.ttpf` (34,411,776 bytes).
- **Fix:** restore that file from your complete copy of the game, and check **Game folder** under **Main**.

### `+0x247af2d` — At the start, after changing the resolution

- **Cause:** the output size has no matching memory pool in the game.
- **Fix:** choose one of the sizes under **Window size** in the launcher, or delete the `resolution` line from `VIctyx-data\data\7952987A\settings.ini`. For speed, keep the window size and lower **Render size**.
- **Ultrawide:** use `3440x1440`, `3840x1200` or `5120x1440`. Do not combine them with a mod that changes the game's display mode, such as VI-Ultrawide.

### `+0x2473e88` — Seconds after the first frame, at a high render size

- **Registers:** `rcx` is the size of the pool and `rax` is above it.
- **Cause:** the game's render targets do not fit in their pool. It has been seen at 4K with **Render size** at Native and every quality option at `ultra`.
- **Fix:** lower **Render size**, or set the options under **Graphics** back to default.

### `+0x2219650` — During the boot screens

- **With `rdx` and `rdi` at `0x882000`:** the Series S profile has no room for native 1080p. Set **Render size** to Quality or Performance, or use the Series X profile.
- **With `rdx` and `rdi` at `0x3fa`:** seen on an Intel Arc 140V with the Series S profile. The cause is not known.
- **Anything else:** please [report it](#5-reporting-a-problem).

### `+0x2237178` or `+0x2237320` — Within a second of the start

- **Cause:** the game could not open its packages. `appdata0.rpf` is missing, damaged or renamed, or `game_scarlett_master.exe` is not in the folder of the `.rpf` files.
- **Fix:** put them in one folder and choose that folder under **Game folder**.

### `+0x1ce6e13` or `+0x29defb1` — While booting, or 1 to 4 minutes into loading

- **Cause:** a `.rpf` file is cut short or partly filled with zeros, after a copy or extraction that was interrupted.
- **Fix:** compare the files with your original copy, first by size, then by checksum: `Get-FileHash -Algorithm SHA256 -LiteralPath 'C:\path\to\packs.rpf'` in PowerShell. Copy any that differ again. A zeroed file can have the right size, and a passing test of the archive says nothing about the extracted files.

### `+0x4dcbc9d` — About 15 seconds after the start

- **Cause:** the game could not set up the default playback device and went on without sound, which fills one of its buffers. VIctyx works around this, so the game should keep running without sound. The log then says `audio: the title found no audio output it could use`.
- **Fix:** in Windows **Settings** → **System** → **Sound** → your device, turn **Spatial sound** to Windows Sonic once, then off again if you like. Restart the game.

### `+0x2279daa` — Minutes into play, at a scripted scene

- **Seen on:** cards with 6 and 8 GB and a low streaming budget.
- **Cause:** the game waits for data while its streaming memory is full, and gives up. This happens when the streaming budget is far below what the game is made for: just under 4000 MB with Series S and 6000 MB with Series X. On cards under 10 GB, VIctyx lowers it by itself to the card's memory less 4 GB, but not below 2400 MB. There is no real fix yet.
- **What helps:**
  1. Set **Streaming budget** under **Advanced** to 0 (automatic). Never set it lower than the automatic value, which the log names: `streamed memory: the title's pool budget lowered from N MB to M MB`.
  2. Use the Series S profile and a lower **Texture quality** instead.
  3. If it goes on and the `card memory` line in the log shows room, raise the streaming budget by a few hundred MB at a time.
  4. With 16 GB of RAM, check the page file (section 2F).

### `+0x2215c35` or `+0x23cf683` — Freeze for 30 seconds, then a crash

The game's own watchdog ended it because nothing moved for 30 seconds. The address does not say what it was waiting for.

- If shaders were being prepared, start again: those already done are kept.
- The log says `no frame begun for` when a frame takes very long, and lists what the threads were doing. The same goes into `VIctyx-data\data\stalls.log`. For an earlier look, use `VICTYX_STALL_S=5`.
- `VICTYX_STACKS_AT_KILL=1` lists the threads at the moment the watchdog fires.
- `VICTYX_TITLE_WATCHDOG=0` turns the watchdog off. A real hang then has to be ended by hand.

## 4. Picture, sound and input

### The game does not react at the title screen

Wait until the counter at the top is done: there is no input before that. If a controller still does nothing, close **Steam** and **DS4Windows**. See [controls](controls-and-input.md).

### Grey screen after the counter is done

The game is waiting. Press **Enter**, **A** or **Start**. If there is sound but no picture for minutes, please report it.

### Unsupported cards

The game needs a card with Shader Model 6.6 mesh shaders, `SV_Barycentrics` and DirectX ray tracing. VIctyx checks this at the start, stops with exit code 78 and writes `host device: unsupported GPU` with the reason.

- **RX 5000 (RDNA 1), Vega, GTX 10 and older:** no mesh shaders or barycentrics. Nothing gets around that.
- **No ray tracing (for example GTX 1650):** **Card without ray tracing** under **Advanced** starts the game anyway. The rays are then computed in shaders, which is slow.
- **Ray tracing tier 1.0 (for example GTX 1660):** runs, with a `host device: DXR tier 1.0` warning, and computes the rays in shaders too.

`host device: no usable D3D12 device` means that no card could be used at all. Update the driver, and check that `bin\D3D12\D3D12Core.dll` is there. On Linux these answers come from vkd3d-proton: keep it and the Vulkan driver current, and check that `VKD3D_CONFIG` has no `nodxr`.

### Blocky shadows

If they clear up after a minute, shaders were still being prepared. Otherwise set the game's RT local shadows to **Low** and **Texture quality** to Full, or try the Series S profile. On NVIDIA, these lines in `settings.ini` have helped: `directional_screen_space_shadow_quality = 0`, `rt_directional_shadows = low` and `shadow_soft_shadows = low`.

### Colored fringes along water, or colored blocks in Focus

On smaller cards VIctyx lets some render targets share memory. If you see this, try `VICTYX_ALIAS_SHARE=0`. It costs 1 to 1.5 GB of video memory.

### White picture after Alt+Enter

This has been seen with a 4K picture on a 1440p screen. Set **Window size** to your screen's size, or play in a window.

### Stutter while driving

New shaders are being made. It gets better as you play. Tick **Fewer shader hitches** under **Advanced**, and keep the page file on an SSD.

### Subtitles or the caller's picture flicker

Turn **Frame generation** off.

### Stuck in first-person view

Press **F7**, or set F10 → **Controls** → **First-person view** to off. It is a setting, not part of your save.

### `controls.ini` seems to be ignored

Search the log for `controls.ini`. It says `loaded custom controls.ini` with the path, or `no controls.ini found` with every place it looked. Put the file beside `VIctyx.exe`.

### Shaders are prepared again at every start

The counter includes shaders that only need loading, so a large number is not a rebuild. **New** is how many were really made.

- They are made again after a driver update, after a VIctyx version that changes the shader translator, and after a change of some `VICTYX_` settings.
- Otherwise something deletes `VIctyx-data\cache`, or you start a second copy with its own `VIctyx-data`.
- The log says which it was: `pipelines: warm start reusing N blobs, K made without (cold rebuild)` or `(warm reuse)`.
- On NVIDIA, a shader heap that is too small also causes this (section 2A).

If shaders made earlier still hitch on first use, close the game and delete only `warm-manifest-v1.bin` in `cache\pipelines\blobs-...\`. It is made again at the next start.

### Antivirus warnings

A few scanners flag the launcher or the setup with names such as `Wacatac.B!ml`, `ml.score` or `high confidence`. Those are guesses by a machine-learning model, not a match with a known virus: the files are new, are not signed, and the setup carries the program inside itself. The launcher goes online only to GitHub, to look for updates and to fetch the add-ons you choose.

If your antivirus removes a file, use the zip instead of the setup, and report the file to the antivirus maker as a false positive. Compare the file's checksum with the one on the [release page](https://github.com/advantyx/VIctyx/releases): [checking a download](releases.md#verifying-a-download). You can also build it yourself from the source.

### Linux

Linux is untested with VIctyx. Build and start it with the `linux/` scripts: see [linux.md](linux.md). These have been reported for the engine it is built on:

- **The interface shows but the world is black:** Wine's own `d3dcompiler_47.dll` is in use. `linux/setup.sh` installs Microsoft's.
- **NVIDIA, 12 GB, Series X, memory fills up:** try `VICTYX_ALIAS_SHARE=1`, then `VICTYX_WINE_NO_SPARSE=0`. If the second gives a mapping error, set it back to `1`.
- **AMD, broken picture from the second start on:** `VICTYX_PIPELINE_BLOBS=0`.
- **AMD, `ring comp_1.1.0 timeout` in `journalctl -k`:** add `memory_allocator_skip_clear` to `VKD3D_CONFIG`.
- **RX 9000, device removed after some minutes with ray tracing:** use Mesa 26.3 or newer, or `RADV_DEBUG=bvh4` on Mesa 26.2.
- **`Unable to read VR Path Registry`** is harmless.

## 5. Reporting a problem

1. In the launcher, open **Sessions** and press **Save report**. The zip holds the newest logs, your settings, your PC's parts, your mods and the last sessions' records, with your name and folders taken out. Nothing is sent. **Copy summary** copies a few lines (version, PC, settings, the last session, the last log line) to paste in a chat.
2. Look through it, then attach it to an [issue](https://github.com/advantyx/VIctyx/issues). Search first: someone may have reported the same.
3. After a crash, say when it happened. The zip has the crash log and the stall log with the rest.
4. Say what you were doing, whether it happens again, and what you changed.

**Do not attach `crash-*.dmp` files.** They can hold names, paths and tokens from the game's memory.

On Linux, run `./linux/run.sh --zip-logs` instead.

### The start of the log

Each run begins with what it is and what it runs on:

```text
VIctyx         build beta-0.1, commit 0123456789ab
exe            victyx-engine.exe 41234432 bytes, SHA-256 <64 hex digits>
os             Windows 10.0 build 26100
cpu            AMD Ryzen 7 7800X3D 8-Core Processor, 16 logical processors
memory         32768 MB of RAM; commit limit 40960 MB (RAM and page file)
launch         --console series-s --execute; VICTYX_CONTROLS=mnk VICTYX_DATA_DIR=<path> ...
```

A `gpu` line follows once the card is in use. No computer name, account name or serial number is written there.

### "does not translate" lines

`shader: 29 of the title's 29 compute programs without a DXIL part did not translate` is normal and harmless. A `WARN` line with `shader: does not translate` and a `hash=` is another shader: include it in a report.
