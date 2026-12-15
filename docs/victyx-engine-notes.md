# Engine notes

What VIctyx changes in the engine it started from, why, and what it measured. This page is for people working on
the engine; players want [VICTYX.md](../VICTYX.md).

All numbers come from one PC: Radeon RX 7900 XTX (24 GB), Ryzen 7 9800X3D, 32 GB of RAM, Windows 10, frame
generation off. Every switch named here is described in [environment-variables.md](environment-variables.md).

## Speed

Riding the same lap of the city at 4K output (FSR 3.1 at Performance, so 1920x1088 rendered, ray tracing on,
December 2026), VIctyx averaged about 53 to 54 fps; at FSR Quality (2560x1440 rendered), about 46.

- **Draw sort** (`VICTYX_DRAW_SORT`). On this card the first draw after a pipeline change costs about three times as
  much as one that reuses the pipeline. Mesh draws whose order cannot show (a depth test that keeps the nearest pixel,
  nothing blended, nothing stored or counted) are held back and recorded pipeline by pipeline. Pipeline changes among
  them fall from about 2,200 to under 400 a frame.
- **Native half precision** (`VICTYX_NATIVE_HALF`). The game's 16-bit float math runs as the card's own 16-bit
  operations, which round once to nearest as the console's do, instead of some 45 integer instructions each. GPU tests
  hold it bit for bit to the console's model.
- **Replacement shaders** (`shaders/replace`). They let the game's ray tracing use the card's hardware. Leaving them
  out did not change the frame rate here, but ray-traced reflections of buildings went missing.
- **Copies into upload memory** use 32-byte moves, which are up to ten times faster there than `rep movsb` in small
  ranges.

The graphics card is the limit at every size from 720p to 4K. About 17 ms of its frame stays the same whatever the size,
and each megapixel drawn adds about 0.9 ms.

## Stability on Radeon

- **First entry into the world.** With a driver cache that had never seen the program (new install, renamed program,
  driver update), the first world entry used to lose the graphics device after about 12 seconds. Ray-traced passes are
  left out for the first 30 seconds of such a start (`VICTYX_FIRST_ENTRY_WALK_HOLD`). If the device is lost anyway, the
  game is started again once (`VICTYX_FIRST_ENTRY_RELAUNCH`).
- **Ray walks that end** (`VICTYX_RAY_GUARD`). Translated shaders walked a ray in a loop that only the driver could end.
  The walk is now given up after 65,536 steps, and a ray with an infinite origin or direction is not traced. It costs no
  measurable time.
- **List marks** (`VICTYX_LIST_MARKS`). The card notes each command list, pipeline change or draw it begins and ends, so
  a report after a lost device says where the card stood. They cost 3 to 5%, against about 10% for D3D12's own
  device-removed data (`VICTYX_D3D12_DRED`).
- **D3D12 validation.** Discarded targets used again in the same submission, uploads racing with unmapped memory, and
  depth targets smaller than the output were all undefined in D3D12 and are now done in a defined way.

## Picture

- **Smoke, fire and muzzle flashes without hard rectangles.** A 16-bit interpolated value
  goes into the half of the register the game's program asks for, with its clamp and scale.

## Measuring

- **The lap** (`VICTYX_TOUR=1`, the launcher's **Benchmark**). The player is carried round a fixed 4.7 km loop of the
  city. Two runs of one build usually agree within about 1%. It works with game build 1.0.2.1 only.
- **Card time by kind of work:** `VICTYX_CARD_TIMES`, and `VICTYX_CARD_TIMES_WATCH` for named programs.
- **Where the game's threads spend their time:** `VICTYX_SAMPLE`.

On a 60 Hz screen without variable refresh, every frame slower than 16.7 ms waits for the next refresh. The game then
shows a flat 30 fps whatever the settings, so nothing can be compared there.

## Memory

The Series X profile uses about 24 GB of RAM and 12 GB of video memory, the Series S profile about 18 GB and 9.5 GB. The
graphics driver also keeps its own copy of the prepared shaders on the Windows drive.

Smaller cards were only imitated with memory budgets on the 24 GB card. With the Series S profile, a streaming budget
(`--stream-budget`) of 3,000 MB still drew everything in 7.8 GB, 2,600 MB left coarse buildings and people, and
2,200 MB fell apart when the camera turned. An 8 GB card is therefore at the edge.

## Adding a replacement or an add-on

- How a replacement shader is named, built and checked: [shaders/replace/README.md](../shaders/replace/README.md).
- The launcher's add-ons are fixed versions, each held to the SHA-256 written in `launcher\AddOns.cs`.

Who made what: [credits.md](credits.md).
