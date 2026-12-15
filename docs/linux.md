# Running VIctyx on Linux (Proton / Wine)

There is no ready-made Linux download: you build VIctyx from source with the scripts in `linux/`, then start it with them. `victyx-engine.exe` is compiled on Linux as a Windows `x86_64-pc-windows-msvc` program with `cargo-xwin`, and runs through `umu-launcher` and Steam Proton (`vkd3d-proton`).

**Linux is untested with VIctyx.** The scripts and the notes on this page come from the engine VIctyx is built on, where players used them. The Windows launcher (`VIctyx.exe`) is not part of this: settings are in the F10 menu and in `linux.env`.

## What you supply

This repository contains no game files, Windows system DLLs, Windows SDK files or graphics vendor binaries. You need:

- **The game**: your own copy, build 1.0.2.1 (`game_scarlett_master.exe` and its archives).
- **Proton**: installed through Steam (`Proton - Experimental`, or on AMD a recent GE-Proton, see [AMD](#amd)).
- **Windows SDK for building**: `cargo-xwin` downloads it into your user cache at build time.
- **Native `d3dcompiler_47.dll`**: `linux/setup.sh` puts it in your Proton prefix with `winetricks`. If winetricks installs the known 2013 version, setup replaces its 64-bit DLL with the one from Microsoft's Windows SDK, because the old one cannot compile shader model 5.1.
- **NVIDIA DLSS or AMD FSR DLLs (optional)**: `nvngx_dlssg.dll` and `nvngx_dlssd.dll` come from your NVIDIA driver's Wine folder, if it has them; you supply `nvngx_dlss.dll` yourself (NVIDIA publishes it at <https://github.com/NVIDIA/DLSS>). On AMD, `linux/setup.sh` downloads AMD's FSR DLLs.

Caches, saves, logs and the Proton prefix are kept outside the repository: `~/.local/share/victyx` and `~/.cache/victyx` by default, or the folder you name in `VICTYX_HOME`. The scripts refuse a folder inside the repository.

---

## Requirements

### Nix / NixOS

The included [flake.nix](../flake.nix) provides every non-Rust build and runtime dependency (`cargo-xwin`, unwrapped `clang-cl`, `lld-link`, `dxc`, `umu-run`, `winetricks`, `cabextract`). You only need `rustup` with the toolchain from [rust-toolchain.toml](../rust-toolchain.toml) and `x86_64-pc-windows-msvc`:

```bash
rustup toolchain install 1.98.1 --profile minimal --target x86_64-pc-windows-msvc
```

Choose whichever workflow you prefer:

The scripts under `linux/` enter `nix develop` by themselves when `nix` is installed and a tool is missing (set `VICTYX_NO_NIX_AUTO=1` to disable). They start the shell from a copy of `flake.nix` and `flake.lock` in `nix-flake/<hash>/` under the cache directory.

### Arch / Fedora / Debian & Ubuntu

Install the build tools and the Proton tools with your package manager:

- **Arch Linux**: `pacman -S clang lld llvm cargo-xwin directx-shader-compiler umu-launcher winetricks cabextract`
- **Fedora**: `dnf install clang lld llvm cargo-xwin directx-shader-compiler umu-launcher winetricks cabextract`
- **Debian / Ubuntu**: install `clang`, `lld`, `llvm`, `winetricks`, `cabextract`, `umu-launcher`, run `cargo install cargo-xwin`, and take `dxc` from the DirectXShaderCompiler releases.
- **All distros**: install the pinned Rust target with `rustup toolchain install 1.98.1 --profile minimal --target x86_64-pc-windows-msvc`.

A package that your distribution does not have under that name comes from its own project's page.

Install **Proton - Experimental** through Steam (or set `PROTONPATH=/path/to/proton`). On a PC with two graphics chips, make sure the Vulkan driver for the fast one is installed.

---

## Quickstart

1. **Build `victyx-engine.exe` and the replacement shaders:**

   ```bash
   ./linux/build.sh --install-toolchain
   ```

   Pass `--diag` for a diagnostics build or `--tracy` for a Tracy build.

   If the build fails and the path of your checkout has non-ASCII characters in it, try a plain path (for example, `/home/you/victyx`).

2. **Prepare the folders, the Proton prefix, `d3dcompiler_47.dll` and the DLSS or FSR files:**

   ```bash
   ./linux/setup.sh --skip-d3dcompiler
   ```

   For NVIDIA DLSS, pass `--dlss-dir /path/to/folder` with the folder that holds `nvngx_dlss.dll` (or copy that file into `~/.local/share/victyx/dlss/`). `./linux/setup.sh --check` shows the state of the setup and changes nothing.

3. **Start the game:**

   ```bash
   ./linux/run.sh /path/to/game/game_scarlett_master.exe
   ```

   The log is `~/.local/share/victyx/play.log`, and it is also shown in the terminal (`--no-tail` turns that off). `--dry-run` prepares everything without starting the game.

The default is the Series X profile. On a card with 12 GB or less, use Series S: `./linux/run.sh /path/to/game -- --console series-s`, or F10 → **Display** → **Console**.

---

## Persistent configuration (`~/.config/victyx/linux.env`)

Copy [linux/config.example.env](../linux/config.example.env) to `~/.config/victyx/linux.env` to keep your game path, data folder (`VICTYX_HOME`), Proton path and other `VICTYX_*` settings:

```bash
mkdir -p ~/.config/victyx
cp linux/config.example.env ~/.config/victyx/linux.env
```

With `VICTYX_GAME_EXE` set there, the game starts with:

```bash
./linux/run.sh
```

`linux/run.sh` makes folders in unusual places (and the targets of symlinks, such as DLSS DLLs elsewhere) visible to Proton's container through `PRESSURE_VESSEL_FILESYSTEMS_RW`.

The streaming budget is in F10 → **Memory** → **Streaming budget**, or goes to `victyx-engine.exe` after `--`, as in `./linux/run.sh -- --stream-budget 3000`; either takes effect at the next start. The frame-rate cap is `VICTYX_FRAME_RATE` in `linux.env` (default `60`).

The [environment-variable reference](environment-variables.md) lists accepted values. Quote values with spaces, such as `VICTYX_UPSCALER_SCALE="ultra performance"`, use `VICTYX_FRAME_GENERATION=off` to turn generated frames off, and `VICTYX_TEXTURE_DETAIL=2` for textures two levels down. `--print-env` shows what the script passes on. `play.log` has a summary of the settings at start, and a warning for each value it did not accept.

---

## GPU and driver notes

Choose the upscaler and its mode in F10 → **Upscaling**. With no saved choice, VIctyx takes DLSS or FSR when available, in Performance mode. Setting `VICTYX_UPSCALER` or `VICTYX_UPSCALER_SCALE` overrides the F10 row and locks it.

### NVIDIA

- The script sets `PROTON_FORCE_NVAPI=1`, `VKD3D_FILTER_DEVICE_NAME=NVIDIA`, `DXVK_FILTER_DEVICE_NAME=NVIDIA`, and a lasting NVIDIA shader cache outside the repository.
- With `nvngx_dlss.dll` present it sets `VICTYX_DLSS_PATH` and `VICTYX_REFLEX=boost`. With `nvngx_dlssg.dll` as well, it **turns 2x frame generation on** (`VICTYX_FRAME_GENERATION=off` in `linux.env` turns it off).
- The frame generator is left unnamed on purpose. DLSS frame generation needs an RTX 40 or newer card (RTX 20/30 answer `0xBAD00001`, `FeatureNotSupported`), and a generator named in `VICTYX_FRAME_GENERATOR` is not replaced when it fails. Unnamed, DLSS's is used where it can generate and FSR's where it cannot.
- `VKD3D_CONFIG=pipeline_library_app_cache` keeps compiled pipelines in VIctyx's own disk cache instead of a second time in `vkd3d-proton.cache`.

### AMD

- The script sets `AMD_VULKAN_ICD=RADV` unless you set it.
- `linux/setup.sh` downloads AMD's signed FidelityFX DLLs (SDK v2.4.0: loader, FSR 4 upscaler, frame generation) from AMD's GitHub page into `~/.local/share/victyx/fsr/` and checks their SHA-256. `--skip-fsr` skips this; a failed download only warns and leaves FSR off. `linux/run.sh` then sets `VICTYX_FSR_PATH` to that folder. A `VICTYX_FSR_PATH` of your own (a `Z:\...` Windows path) takes precedence.
- FSR 4 itself (not 3.1) and its frame generation need a Proton that reads `PROTON_FSR4_UPGRADE` and has an `amdxc64.dll` exporting `UpdateFfxApiProviderEx` (GE-Proton 11, proton-cachyos). When `PROTONPATH` is unset, the scripts pick the newest such Proton before Proton Experimental, which runs FSR 3.1 only, and `linux/run.sh` sets `PROTON_FSR4_UPGRADE=1`. The log's `runs=` on the `FSR: the title's upscaler context made` line says which version runs.
- Use GE-Proton 11-16 or newer: 11-3 crashed RADV 26.2 in `vkCreateComputePipelines` right after ray tracing started. The scripts skip GE-Proton 11 builds before 11-16 on AMD.
- Frame generation: `VICTYX_FRAME_GENERATION=2x`. FSR's does not start on a prefix that reports Windows 10, so `linux/run.sh` makes the prefix report Windows 11 to `victyx-engine.exe` (`VICTYX_WIN11=0` leaves the prefix as it is).
- `VICTYX_AMD_GLASS_PREPASS=1` by default: the breakable-glass prepass is left out only for AMD's Windows driver, which RADV is not.

### AMD BC-250 (UMA override)

A BC-250 system was reported to show its 15.2 GiB of shared RAM as a 3.50 GiB host-visible heap plus a 7 GiB device-local heap. Under Proton, vkd3d then reports 7 GiB of dedicated video memory. VIctyx takes a chip for an integrated one only up to 4 GiB, so the log says `uma=false source="d3d12-arch1"` and the BC-250 is treated like a separate card. If that is your GPU, put this in `~/.config/victyx/linux.env`:

```bash
VICTYX_UMA="1"
```

Then start the game and look for `uma=true` and `source="env"` on the `host device: memory architecture` line in `play.log`. Remove the line to go back to automatic; `VICTYX_UMA="0"` forces the opposite. Whether this prevents running out of memory is unverified.

---

## Screen blanking

A gamepad does not count as activity on X or Wayland, so the screensaver or the desktop's idle timer can blank the screen in the middle of a game. While the game runs, `linux/run.sh` keeps the screen awake and leaves your settings as they were afterwards:

- **GNOME and KDE (Wayland or X11)**: holds a session inhibitor with `gnome-session-inhibit` or `kde-inhibit` (from `gnome-session` / `kde-cli-tools`) when it is installed; without it, or if it exits at once, the script says so. Whether `kde-inhibit --power --screenSaver` holds off both the screensaver and suspend on Plasma 5.27 and 6 is not verified.
- **COSMIC**: its idle daemon (`cosmic-idle`) reads only `org.freedesktop.ScreenSaver`, so the script holds an inhibitor there with `linux/screensaver-inhibit.py`. That needs `python3` with PyGObject (`python-gobject` on Arch, `python3-gi` on Debian and Ubuntu, `python3-gobject` on Fedora); without it the script says so.
- **X11 without a session inhibitor**: switches off the X server's screensaver and DPMS with `xset`, then restores what `xset q` reported. This covers window managers without a desktop environment, but not idle daemons such as `xscreensaver`, `xautolock` or `xidlehook`, which keep their own timers. If the script is killed with `SIGKILL`, the next start on that display restores the old settings (saved in `$XDG_RUNTIME_DIR`); to restore the defaults by hand, run `xset s default +dpms`.
- gamescope (Steam Deck Game Mode) is left alone. Other Wayland compositors are not handled.

Set `VICTYX_LINUX_INHIBIT_IDLE=0` (environment or `linux.env`) to turn this off.

---

## First start, keys and controllers

- **First start**: every shader is prepared at the title screen, with progress on screen, and the game takes no input until it is done. This can take well over 15 minutes. Then press **Enter**, **A** or **Cross**. Later starts read them from the disk cache.
- **Keys**:
  - `F9`: performance panel (small, medium, large, off).
  - `F10`: settings menu.
  - `Alt+Enter`: borderless full screen. `VICTYX_DISPLAY_MODE=borderless` starts that way.
- **Controllers**: DualSense and DualShock 4 controllers work over Bluetooth or USB. Button icons follow the last device used (a pad read through SDL shows Xbox icons; see [Controls and input](controls-and-input.md)). To keep one style, set `VICTYX_PROMPTS=xbox` or `VICTYX_PROMPTS=playstation` in `linux.env`.

---

## Troubleshooting

After a problem, run `./linux/run.sh --zip-logs` with the same configuration as the game. It puts `play.log`, the settings, the crash logs and `stalls.log` (if there is one) in a zip. Look through it before sharing it.

If you run `victyx-engine.exe zip-logs` directly, set `VICTYX_DATA_DIR` to the same Wine path used during play, or that run's `stalls.log` is left out.

- **NVIDIA: clothing stretches into flickering spikes.** Put `VKD3D_DISABLE_EXTENSIONS=VK_NV_raw_access_chains` before your usual `./linux/run.sh` command for one run. If you already disable other extensions, keep those and add this one. On an RTX 5090 the spikes came and went with that extension.
- **NVIDIA: the game hangs when you change graphics settings with MVFG 2x on.** Start with `VICTYX_FRAME_GENERATION=off`, then change the setting. This helped on an RTX 3060 12 GB with GE-Proton 11-16.
- **Ray tracing off, or shader compile errors**: run `./linux/setup.sh` to install Microsoft's own `d3dcompiler_47.dll`. Wine's version may fail on `RWByteAddressBuffer::Load4`; Microsoft's 2013 version can fail with `X3506: unrecognized compiler target 'cs_5_1'` or `vs_5_1`. Setup recognizes that version and replaces it, keeping the original as `d3dcompiler_47.dll.old-2013`. Other versions are left alone. Then look for `host ray tracing: on` in `play.log`; the DLL being there does not prove that it works.
- **Crash at startup (`int3` / `0x80000003`) with your own resolution**: leave `VICTYX_RESOLUTION` unset with the Series X profile. The game reserves a fixed 64 MiB for a 4K picture and can stop when a lower resolution leaves too much of it unused. The window is scaled by itself.
- **Blank or frozen window with X11 compositors (`picom` and others) or tiling window managers**: switch to full screen and back with your window manager or `Alt+Enter`.
- **NVIDIA: the same long stalls every session, although VIctyx's pipelines load from its cache**: look at the NVIDIA driver's own shader cache, `gl-shader-cache` in the cache folder. When its index files (`*.toc`) stop changing after a session while its data file keeps growing, the driver compiles the same shaders again each time. Quit VIctyx, move the `gl-shader-cache` folder elsewhere and start again; the driver builds it anew during the next session. One player's stalls went from up to 90 s to 3.5 s at most.
- **No picture at all, then a crash at `+0x2215c35` after 20 to 30 s (frame 0)**: seen on one NVIDIA PC with Proton Experimental `experimental-11.0-20261123b`, where GE-Proton 11-17 worked. `play.log` has `stall: no frame begun for 20 s (frame 1)` and no `swap chain: presenting` line. The cause is not known. `linux/run.sh` prints a note after such a run and names an installed GE-Proton 11-16 or newer to try (`PROTONPATH=/path/to/GE-Proton11-17 ./linux/run.sh ...`).
- **Stalls or black frames**: start with `VICTYX_STALL_S=5` (writes all thread stacks to the log at a stall) or `VICTYX_CAPTURE="Z:\\home\\you\\victyx-capture"` (saves shown frames as PNG files; the folder is a Windows path), for example `VICTYX_STALL_S=5 ./linux/run.sh`.
