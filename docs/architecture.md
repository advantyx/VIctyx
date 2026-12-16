# Architecture

This is a map of the source for contributors. For installing and playing, see [VICTYX.md](../VICTYX.md). Read
[CONTRIBUTING.md](../CONTRIBUTING.md) before opening a pull request.

## Workspace map

The root [Cargo.toml](../Cargo.toml) defines a Rust workspace containing `apps/*` and `crates/*`. The following entry points are useful when tracing a bug to its owning subsystem.

| Component | Responsibility |
| --- | --- |
| [`apps/victyx`](../apps/victyx/src/main.rs) | The program, `victyx-engine.exe`: commands, inspection, translation, runtime startup and diagnostic reports. |
| [`victyx-core`](../crates/victyx-core/src/lib.rs) | Shared configuration, filesystem policy, logging, localization and switches. |
| [`victyx-pe`](../crates/victyx-pe/src/lib.rs) | Read-only PE32+ analysis in [`image.rs`](../crates/victyx-pe/src/image.rs) and COFF import-library analysis in [`implib.rs`](../crates/victyx-pe/src/implib.rs); not the place for executable patching. |
| [`victyx-loader`](../crates/victyx-loader/src/lib.rs) | Image preparation, native module loading, import resolution and TLS/thread lifecycle. |
| [`victyx-hle`](../crates/victyx-hle/src/lib.rs) | Console system API implementations, import registry, host pass-through policy, and the settings file and F10 menu. |
| [`victyx-gpu`](../crates/victyx-gpu/src/lib.rs) | Console graphics API implementation on host D3D12: resources, descriptors, queues, pipeline states, upscaling, frame generation and frame pacing. |
| [`victyx-shader`](../crates/victyx-shader/src/lib.rs) | Shader container parsing, GFX10 translation and host shader emission. |
| [`victyx-formats`](../crates/victyx-formats/src/lib.rs) | Pure platform data-format transformations: texture layouts in [`texture.rs`](../crates/victyx-formats/src/texture.rs), BCPack in [`bcpack.rs`](../crates/victyx-formats/src/bcpack.rs), and XMA in [`xma.rs`](../crates/victyx-formats/src/xma.rs). |
| [`victyx-pipeline`](../crates/victyx-pipeline/src/lib.rs) | Deterministic offline converters and content-addressed caching of their outputs. |
| [`victyx-game`](../crates/victyx-game/src/lib.rs) | Title-specific build identification, container formats, settings and hook definitions. |
| [`victyx-ui`](../crates/victyx-ui/src/lib.rs) | What VIctyx draws itself: the F9 panels, the F10 menu's picture, the shader progress card and the benchmark card. Pictures from plain data, no D3D12. |
| [`victyx-tracy`](../crates/victyx-tracy/src/lib.rs) | Optional profiling instrumentation shared across subsystems. |

Outside the workspace:

| Folder | What it holds |
| --- | --- |
| [`launcher`](../launcher) | `VIctyx.exe` and the setup, in C# (WPF, .NET Framework 4.8). `VIctyx.cs` is the window, `AddOns.cs` the Add-ons tab, `Mods.cs` the Mods tab, `ModBrowser.cs` the Get mods tab (PortWatch's list, installs from GitHub releases), `WindowSize.cs` the window's size and scale, `Sessions.cs` the Sessions tab and the report, `Storage.cs` storage and save checkpoints, `Checks.cs` the checks before a start and whether a preset fits, `UserPresets.cs` the player's own presets, `Setup.cs` installing and removing. It starts `victyx-engine.exe` with environment variables. |
| [`shaders/replace`](../shaders/replace) | Replacement shaders in HLSL. The engine's build script compiles them into `target/shader-replace`. |
| [`locales`](../locales) | Texts of the menu and panels. |
| [`linux`](../linux) | Build, setup and start scripts for Linux ([linux.md](linux.md)). |
| [`tools/release`](../tools/release) | `package.ps1`, which makes a release. |

## How the pieces fit together

- The command line coordinates commands and runtime startup. Shared configuration and logging live in `victyx-core`, rather than in individual commands.
- `victyx-pe` reads image metadata. `victyx-loader` handles native loading and import binding; `victyx-hle` supplies console API implementations and decides which host imports are allowed. Keep parsing separate from runtime side effects.
- Graphics calls cross into `victyx-gpu`. Shader translation is a separate concern in `victyx-shader`; pure format transformations belong in `victyx-formats`. The offline conversion cache in `victyx-pipeline` is not the GPU's runtime pipeline or shader cache.
- For offline `victyx-engine translate`, `VICTYX_HOST_MAX_WAVE=32` selects the 32-lane host path and `VICTYX_HOST_NVIDIA=1` enables NVIDIA-specific shader emission. These are translation overrides; they do not replace runtime GPU detection in `victyx-gpu` (see [`translate.rs`](../apps/victyx/src/translate.rs)).
- Title-specific behavior belongs in `victyx-game` where appropriate. Profiling instrumentation is exposed through `victyx-tracy` and the `tracy` build feature.

## Choosing a first change

1. Look through the open issues and pull requests for the same problem.
2. Follow the entry point above to the owning module. Reproduce the problem on current `main` and add a focused regression test for code fixes. Prefer synthetic test inputs when practical.
3. Keep platform-specific work behind a check for that platform. Saved pipelines are tied to the graphics card and driver they were made on; keep it that way.
4. Keep user-supplied files and generated data outside the repository. Never commit game data, binaries, proprietary assets, dumps or keys.

## Verification

With the MSVC toolchain, the version named in [rust-toolchain.toml](../rust-toolchain.toml):

```text
cargo test --workspace
cargo check --workspace --features diagnostics
cargo build --release -p victyx-engine
```

Say which checks you ran, and keep unit tests apart from testing in the game. Performance changes need numbers from before and after. Any change in `crates/victyx-shader/`, and some in `shaders/`, makes players prepare their shaders again: say so in the pull request. Keep it to one change.
