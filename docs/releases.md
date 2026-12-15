# Releases

Releases are on the [Releases page](https://github.com/advantyx/VIctyx/releases). The source code archives GitHub adds
there are not the program: take the installer (`VIctyx-Setup`) or the zip. Both hold the same files.

## What a release holds

| Part | What it is |
| --- | --- |
| `VIctyx.exe` | The launcher |
| `bin\victyx-engine.exe` | The engine |
| `bin\D3D12\` | Microsoft's DirectX 12 runtime. The engine does not start without it |
| `bin\msvcp140.dll`, `bin\vcruntime140.dll`, `bin\vcruntime140_1.dll` | Microsoft's C++ runtime |
| `bin\release.txt` | Which version this is, for the launcher's **Updates** tab |
| `bin\files.txt` | What the release brought, with each file's SHA-256 |
| `licenses\` | The licenses of VIctyx and of what it uses |
| `bin\shader-replace\` | The replacement shaders. Keep them with the engine of the same release |

No game files are included. Neither are AMD FSR, NVIDIA DLSS and Intel XeSS: the launcher downloads each from its maker when asked.

## Updating

The launcher looks for a new version on GitHub each time it opens, and puts a dot on its **Updates** tab when there is one.
Nothing is installed until you press **Update** there. The tab has a switch for each part: **Check for updates automatically**
is on, **Install updates automatically** is off until you turn it on. Two kinds of version can be followed:

| Kind | What it is |
| --- | --- |
| Stable releases | Tested longest. Numbered by beta: "Beta 0.2" |
| Experimental builds | "Experimental 0.2.1" is the first one made after Beta 0.2. Made when a change has been measured to help, marked "Pre-release" on GitHub. New work sooner, and maybe new problems |

The setup has an **Experimental builds** switch, off unless you turn it on. An install made without it (from the zip, or
before the switch existed) asks the same question once, on the launcher's next start. Either answer can be changed on the
**Updates** tab at any time.

Going from a stable release to an experimental build keeps the stable one in `bin\kept`, and **Go back** on the same tab puts it
back without a download. A download is installed only if its size and SHA-256 are the ones GitHub gives for it.

Without the launcher: run the new setup on the same folder. It takes away what the old version brought and nothing else, so key bindings
(`bin\controls.ini`) and add-ons stay. With the zip, replace `VIctyx.exe` and the whole `bin` folder, rather than copying over it: a replacement shader that a release has
retired would stay behind. Saves, settings and caches are in the data folder and are not touched.

The release notes say what happens to prepared shaders:

| Label | On the next start |
| --- | --- |
| None | Nothing is prepared again |
| Partial | Some shaders are prepared again |
| Full | All of them are, as on a first start |

## Removing

Use Windows' list of apps. Saves, settings and prepared shaders stay in the data folder: delete it yourself.

## Making a release

`tools\release\package.ps1` builds both files from a commit; its first lines say what it needs. `-Version 0.2.0` makes
Beta 0.2. `-Channel experimental -Version 0.2.1` makes the first experimental build after it, which is published as a
pre-release. Attach the zip to both kinds: the launcher updates from it.

## Verifying a download

Each file's SHA-256 is in the release notes. Compare it with the file you downloaded, before extracting it:

```powershell
Get-FileHash -Algorithm SHA256 -LiteralPath "C:\path\to\VIctyx-Setup.exe"
```

The same value means the file is the one that was published. It says nothing about whether the program is free of bugs.

VIctyx is not signed, so Windows may warn about it on the first start. Building it yourself from the source gives the
same program: see [VICTYX.md](../VICTYX.md#building-from-source).
