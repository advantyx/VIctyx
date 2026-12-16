# Setup and first start

The short version is in [VICTYX.md](../VICTYX.md). This page has the steps in full and what to do on other hardware.

VIctyx has been tested on one PC: Windows 10, a Radeon RX 7900 XTX, a Ryzen 7 9800X3D and 32 GB of RAM. NVIDIA and Intel
cards, and smaller Radeon cards, are untested. The advice for them here comes from the code and from players of the engine
VIctyx is built on.

## 1. What you need

- Windows 10 or 11 and a DirectX 12 card with ray tracing and a current driver. (For Linux, see [linux.md](linux.md).)
- Your own copy of the game, build 1.0.2.1: a folder with `game_scarlett_master.exe` in it. None of it is included here.
- 32 GB of RAM for the Series X profile. 16 GB can work with the Low memory preset.
- Room on the system drive: the graphics driver keeps compiled shaders there (about 9 GB on a Radeon after long
  play). VIctyx's own cache goes in its data folder, and grows to some tens of GB.

## 2. First start

1. Run `VIctyx-Setup` and choose a folder, or unpack the zip. Anywhere will do except the game folder and Program Files.
2. Start `VIctyx.exe`. Under **Main**, choose the folder that holds `game_scarlett_master.exe`.
3. Take the preset marked **For this PC**. On an NVIDIA RTX card, also install **NVIDIA DLSS** under **Add-ons** if you
   want it. The launcher offers AMD's FSR or NVIDIA's DLSS when you first press Launch.
4. Press **Launch** and wait at the title screen. Every shader is prepared once, with the count and the time left on
   screen, and the game takes no input until it is done. It can take well over 15 minutes on a slower CPU.
5. Press **Enter**, or **A** on a pad.

For full keyboard and mouse controls, install **truekeys** under **Add-ons**.

### NVIDIA: the shader heap

NVIDIA's driver keeps 512 MB of compiled shaders unless told otherwise, which is too little for this game: it can stutter
or lose the device after loading. In the launcher, open **Advanced** and press the button on the **NVIDIA shader heap**
row (it is there only with an NVIDIA card). Windows asks for Administrator rights. Without the launcher, in an
Administrator PowerShell:

```powershell
& "C:\path\to\VIctyx\bin\victyx-engine.exe" nv-profile --mb 2048
```

Use `1024` on cards with 8 GB or less.

### Laptops with two graphics chips

The fast one is picked by itself. If the game still starts on the slow one, add `bin\victyx-engine.exe` in Windows under
Settings, System, Display, Graphics, and set it to High performance.

## 3. Which preset

| Video memory | Preset |
| --- | --- |
| 14 GB or more | Performance, Balanced or Quality |
| 10 to 12 GB | Low memory |
| 8 GB | 8 GB card |
| 6 GB | 8 GB card, with Render size at Ultra performance. It may still run out |

With less than 24 GB of RAM, take Low memory on a 10 GB or larger card too. A preset that likely does not fit your PC
says so under its name, and pressing **Launch** with settings that do not fit says so once more before the game starts.

**Save as preset**, under the presets, keeps every setting of the window under a name of yours. It is then listed with
the others; right-click it to delete it.

Leave the two memory budgets under **Advanced** as the preset sets them. 0 is automatic: a card under 10 GB then gets a
smaller streaming budget by itself. The 8 GB card preset sets 3000 MB instead; try 0 if the game still runs out of video
memory. One set far too low makes roads and faces go missing.
[Recommended settings](recommended-settings.md) has what players of the same engine report for their cards.

## 4. Updating

- **VIctyx:** run the new `VIctyx-Setup` on the same folder. With the zip, put the new version in place of the old `bin`
  folder and `VIctyx.exe`, and carry over `bin\dlss` and `bin\truekeys` if you have them. Saves, settings and caches are in the
  data folder (`VIctyx-data`, beside the VIctyx folder) and stay. A version that changes the shader translator prepares
  shaders again; its release notes say so.
- **The graphics driver:** shaders are prepared again after a driver update.

Before every update from the **Updates** tab, the launcher keeps your saves in a checkpoint. They are listed under
**Files**, **Save checkpoints**, where **Make one now** adds one and **Put back** returns the saves of then (the saves of
now are kept in a checkpoint first). The newest 10 are kept.

## 5. Saves from another program

Close both programs first, and keep the old folder until the copied save has loaded.

Under **Files** in the launcher, point **Import saves from** at the older program's `7952987A` folder: the one that holds
both `saves` and `storage`. Other builds of this family keep it under `%LOCALAPPDATA%\<name>\data\7952987A`, or in
`data\7952987A` beside their program. It is copied once, at the next **Launch**, and only where VIctyx has no saves yet.

## 6. Frame generation

Turn it on under **Main**. AMD's frame generator, which comes with VIctyx, is not tied to one make of card; NVIDIA's needs
an RTX 40 or newer card and the DLSS add-on. Which one is used is under **Picture**, after the first start.
[Frame generation](frame-generation.md) has the details.

## 7. Starting without the launcher

In PowerShell, with your own folders:

```powershell
$env:VICTYX_DATA_DIR = "D:\VIctyx-data\data"
$env:VICTYX_CACHE_DIR = "D:\VIctyx-data\cache"
& "D:\VIctyx\bin\victyx-engine.exe" run "D:\Game\game_scarlett_master.exe" --execute --console series-x
```

Use `--console series-s` for the lighter profile. Settings are environment variables, listed in
[environment-variables.md](environment-variables.md).

## 8. Mods

The **Mods** tab lists the `.dll` and `.asi` files the game loads when it starts, from VIctyx's `mods` folder (beside
`VIctyx.exe`), `bin\mods`, and `%LOCALAPPDATA%\victyx\mods`. Each has a switch: off moves the file into an `off` folder
beside it, which the game does not look in. **Add a mod** copies files into VIctyx's `mods` folder. **Start without mods**
leaves every mod out at the next start without moving anything, for finding out whether one causes a problem.

A mod runs inside the game with the game's rights. Add only files from people you trust: VIctyx does not check them.
