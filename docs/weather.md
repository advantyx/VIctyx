# Weather fix (game build 1.0.2.1)

The game's weather can stay on one preset (usually clear and sunny), and its season on the first chapter's
winter, for a whole playthrough. That is a fault of the game itself, not of VIctyx. The **Weather fix** option
puts three things right. It is **off by default** and experimental.

## Turning it on

- In the launcher: **Picture**, **Weather fix**, on (the list is there after the first start), or
- in the game: `F10`, **Display**, **Weather**, **Weather fix**, on, then restart the game (in the classic menu style
  it is on the Picture page), or
- `weather_fix = on` in `data\7952987A\settings.ini` in the data folder, or
- `VICTYX_WEATHER_FIX=1` (`VICTYX_WEATHER_FIX=0` forces it off, whatever the file says).

It is read once at start. The log (`logs\last-run.log` in the data folder) then has one line:
`weather fix: on for build 1.0.2.1 ...`, or why it was left out. On any other game build nothing is changed.

## What it does

| The game's fault | What the fix does |
|---|---|
| A timed weather hold is only cleared after its end time on a path the weather update skips while a weather type is forced or frozen, so the hold stays. | Clears a hold the game's own test says is past, as the game does. |
| Scripts force a weather type (missions and activities do, on purpose) and some never let go. | Lets go of it through the game's own release (which also ends a freeze) when it is still on ten in-game minutes after a save (the game does not save during a mission), or has been on for a whole in-game day. Never while a timed transition or hold runs. |
| The season stays the first chapter's winter whatever the story's progress, and saves keep it. | Asks the game, through its own function, for the season of the furthest story chapter reached: only forward, only at start, after a load or a time skip, or at a new chapter, and never over a season a script has picked since. |

Which weather a day gets stays the game's schedule: four seasons of two cycles each, every cycle dozens of
authored 24-hour patterns. An in-game day is about 48 minutes. Winter is mostly clear by design; the later seasons
bring the showers and storms. So after turning the fix on, expect the sky to start changing within an in-game day
or two, not at once.

Not covered: rain falling under a clear sky, or a rainy sky with no rain. Nothing here changes how weather is drawn.

## What it touches

- One hook at the entry of the game's weather update. Before it is placed, 23 instructions of the game that use
  the addresses involved, and the first bytes of the four functions hooked or called, are compared with build
  1.0.2.1's. One difference places nothing.
- No file is written and no save is edited. The season and the released lock are set through the game's own
  functions, so a save made afterwards holds them as it holds any season the game sets itself. Turning the fix off
  does not take a season back.
- The game's tables behind pointers are copied before they are looked at, with their sizes capped; a table that is
  not as expected leaves the weather alone.

Lines in the log when it acts: `weather fix: cleared an expired weather hold`, `weather fix: let go of a weather
lock a script left behind`, `weather fix: season set to <season>, as the story stands`.

## Credits

- [lowbit/ps5-gta6-weather](https://github.com/lowbit/ps5-gta6-weather) (GPL-3.0): the analysis of the three
  faults, and the logic for the expired hold, the locks left behind and when a season is asked for, ported from it.
- [VI-Patch](https://github.com/ZiZc3/VI-Patch) "Weather fix" by ZiZc3, TaPiOn- and idarius: the story flags and
  the season each stands for.
- [sov87/larp-weather-fix](https://github.com/sov87/larp-weather-fix) (GPL-3.0-or-later): the forward-only season
  and the release through the title's own function follow it.
- Ports to this build: boludoz (from lowbit's), FIocker (the hook, the address checks, the season
  through the title's own function), maxdoorman (from sov87's).
