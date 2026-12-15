# Controls

Keyboard and mouse, controllers, key bindings and mods.

- **Keyboard and mouse:** tick **Keyboard and mouse** under **Display and controls** in the launcher, or just use them with no controller active. For the fullest PC controls, install **truekeys** under **Add-ons**. It then handles keys and mouse itself, and the keys and settings in section 1 do not apply.
- **Controllers with truekeys:** truekeys ignores controllers unless its `truekeys.ini` in the game folder says `host_pad = keep` (it is `ignore` at first). The launcher's **Deep tune** does not run while truekeys is installed, for the same reason.
- **Controllers:** Xbox controllers work as they are. PlayStation controllers work over USB and Bluetooth (section 2). Others need one extra file (section 3).

With VIctyx, only an Xbox controller and keyboard and mouse have been tested. What is said about other controllers comes from the code and from players of the engine VIctyx is built on.

Where this page gives a `VICTYX_...` setting, put it in the launcher under **Advanced** → **Extra settings**, one `NAME=value` per line.

## 1. Keyboard and mouse

### Capturing and releasing the mouse

- **Capture:** wait until the shaders are prepared, then click inside the game window.
- **Release:** **`F10`** (opens the settings menu) or **`Alt+Tab`**. **`F6`** releases the mouse or captures it again without a menu.
- **Look sensitivity:** while the mouse is captured, **`]`** raises it and **`[`** lowers it, by 1.15 times a press (0.05 to 10). It is saved in `controls.ini`.
- **With a controller connected:** the controller has priority while it is used. Keyboard and mouse come back when it has been idle for 300 ms or is unplugged. With **Keyboard and mouse** ticked in the launcher (`VICTYX_CONTROLS=mnk`), they always work.
- A key press is not lost in a hitch: presses wait up to 1 second for the game to read them, at most 8 per button.

### Default keys

| Action | Key or mouse button | Xbox button |
|---|---|---|
| **Move / steer** | `W` `A` `S` `D` | Left stick |
| **Look / aim** | **Mouse** *(or `I` `J` `K` `L`)* | Right stick |
| **Mouse as right stick (minigames)** | Hold `Alt` | Right stick |
| **Shoot / accelerate** | **Left mouse button** *(or `X`)* | `RT` |
| **Aim / brake / reverse** | **Right mouse button** *(or `Z`)* | `LT` |
| **Sprint** | `Shift` | `L3` |
| **Walk** | Hold `G` | Left stick pushed part-way (`walk_scale`, 0.4) |
| **Confirm** | `Enter` | `A` |
| **Jump / handbrake** | `Space` | `A` |
| **Crouch / back** | `Ctrl` / `Backspace` | `B` |
| **Melee** | `B` | `X` |
| **Interact / enter or leave vehicle** | `F` or `E` | `Y` |
| **Weapon / item wheel** | Hold `Tab` | `LB` |
| **Next inventory panel** | Middle click while holding `Tab` | `LB` + `RB` |
| **Take cover** | `Q` or middle click | `RB` |
| **Cycle weapons** | **Mouse wheel** | D-pad left / right |
| **Look behind** | `C` | `R3` |
| **Focus / special** | `CapsLock` | `L3` + `R3` |
| **Phone / D-pad** | `T` for the phone, arrow keys for the D-pad | D-pad |
| **Map** | `M` or `V` | View |
| **Pause** | `Esc` or `P` | Menu |
| **VIctyx settings** | **`F10`** | `View` + `Menu` (`Create` + `Options` on PlayStation), or `LB` + `RB` + `View` |
| **Performance panel** | **`F9`** | |
| **First-person view** | **`F7`** | |
| **Half-pressed triggers** *(safe drilling)* | **`F11`** | |
| **Borderless window** | **`Alt + Enter`** | |

### The settings menu (F10)

- **Mouse:** click a row to change it, use the arrows on the row to step through its values, click a tab to open it, scroll with the wheel, and right-click (or `Esc`) to go back. Keys and controller work too. This is for the default **VIctyx** menu style; the plum and classic styles take keys and controller.
- **What you changed** is marked on its row and tab, and listed in a last tab, **Changed**, which is there only while something differs from its default. `F` (or `Y` on a controller) resets the open tab; on **Changed** it resets everything listed.
- **Export and import:** **Display** → *Menu* → **Export settings** writes every F10 setting and your controls to `victyx-settings-export.ini` beside `settings.ini`. **Import settings** reads such a file. Folders, paths and the memory budgets are left out, because they depend on the PC. Settings fixed by the launcher or an environment variable are skipped.

### The performance panel (F9)

`F9` goes through small, medium, large and off:

- **Small:** FPS, frame-time graph, 1% low, GPU use.
- **Medium:** also 0.1% low, worst frame, the bottleneck, GPU and memory meters.
- **Large:** frame times, FPS and bottleneck over the last minute, the busiest CPU thread, and the current bottleneck (GPU, CPU or frame cap).

Long frames and time under 30 FPS show in orange. F10 → **HUD and stats** sets the size shown at the start.

### Changing keys

Two ways:

- **In the game:** key bindings are in the classic menu. Open F10 → **Display** → **Menu style** → classic, then its **Controls** page. Changes are saved to `controls.ini`.
- **By file:** copy [controls.example.ini](controls.example.ini) into the folder of `VIctyx.exe`, rename it to `controls.ini`, edit it and restart the game. The file is optional.

**Controls profile** is the first row of that page, and `profile` in the file. **Classic PC** is the table above, **Modern PC** is another layout, and **Custom** is what you get when you change a key. Choosing a profile replaces the keys and keeps the mouse settings.

Some names in the file differ from what the button does in the game: `sprint` is Xbox A (jump), `crouch` is L3 (sprint) and `reload` is Xbox B (crouch).

A value in `controls.ini` wins over the launcher and over environment variables. If the launcher's **Mouse sensitivity** seems to do nothing, look for `sensitivity` in that file. Mouse sensitivity, invert Y, wheel direction and vehicle auto-center are also under F10 → **Controls**, take effect at once and are saved in the file.

### Vehicles

- **Keyboard driving** (on in Classic PC; `keyboard_driving`): `W` / `S` are gas and brake, `A` / `D` steer, `Space` is the handbrake, `Shift` / `Ctrl` lean. In the cinematic camera and shop menus, `Shift` and `Ctrl` keep their normal actions.
- **Horn, radio, headlights:** `G`, `Q` and `H`. While `Tab` is held they keep their on-foot action. For a vehicle with boost, try the horn key.
- **Putting the phone away at the wheel** (`wheel_phone_back`, on): after the phone key, `Ctrl` goes back instead of leaning until 8 seconds pass without phone input. `Backspace` always works.
- **Vehicle camera:** `F8` goes through auto-center `auto`, `off` and `on` and saves it. `vehicle_auto_center = 0` keeps the camera where you left it.
- **`F5`** turns the driving and flying keys off and on, so your keys do in a vehicle what they do on foot. It is off at every start.
- **Flying** (Classic PC): `W` accelerates or climbs, `S` brakes or descends, `A` / `D` are the rudder. `Num5` or `K` pulls the nose up, `Num8` or `I` lowers it, `Num4` / `J` and `Num6` / `L` roll. To take off in a plane, build speed with `W` and keep it held while you pull up. `Space` / `Num0` fire and `G` is the landing gear. The numpad needs NumLock on. `flight_mouse = 1` flies with the mouse.

### Puzzles (swipe, drag, turn)

When a puzzle shows the **R** stick, hold **R** or **Mouse5** and move the mouse. Keep the mouse still to hold the angle, or draw a circle to turn the stick. Let go to center it. **Mouse4** does the same for the left stick. With both held, the mouse moves the one pressed last, so you can set two sticks one at a time. The camera stands still meanwhile. The keys are `left_stick_drag` and `right_stick_drag`, and `stick_drag_range` is how far the mouse moves for a full stick (default 400).

### Half-pressed triggers (safe drilling)

A key presses a trigger all the way, but a few minigames want it held part of the way: the safe drill wants both triggers at different pressures. `F11` turns the trigger keys on and off:

- `A` / `D` lower and raise the left trigger, the `Down` / `Up` arrows the right one. A trigger stays where it is when you let go of the key.
- While they are on, those keys do not steer or press the D-pad, and the mouse buttons press no trigger.
- `F11` again lets both triggers go. They are off at every start.

### Button prompts

Prompts follow the last device you used: keys, PlayStation symbols or Xbox buttons. To fix one kind, use F10 → **Controls** → **Button icons**, or `VICTYX_PROMPTS=keys`, `xbox`, `playstation` or `nintendo`. With **Keyboard and mouse** ticked in the launcher, the kind is chosen once at the start.

## 2. PlayStation controllers (DualSense, DualSense Edge, DualShock 4)

Connect the controller by USB or Bluetooth and start the game. Close **Steam** and **DS4Windows** first: both present the controller as an Xbox one, and it is then seen twice.

PlayStation prompts appear by themselves. With a DualSense you also get:

- **Adaptive triggers:** the game's own trigger effects on L2 and R2, over USB and Bluetooth.
- **Light bar:** follows the game, or a fixed color.
- **Haptics:** over USB only. The controller's speaker stays silent.
- **Touchpad:** on the map, one finger moves it and two fingers zoom. In play, a swipe is a D-pad press.

95% of a trigger's travel counts as fully pressed, because many DualSense triggers stop a little short.

| What | In F10 → **Controls** | Setting |
|---|---|---|
| Trigger strength | **DualSense trigger intensity** | `VICTYX_DS_TRIGGER_STRENGTH` |
| Trigger effects on or off | **DualSense adaptive triggers** | `VICTYX_DS_TRIGGERS` |
| Light bar | **DualSense light bar** | `VICTYX_DS_LIGHTBAR` (also `#RRGGBB`) |
| USB haptics and their strength | **DualSense USB haptics** and gain | `VICTYX_DS_HAPTICS`, `VICTYX_HAPTICS_GAIN_DB` |
| Touchpad | | `VICTYX_DS_TOUCHPAD`: `map`, `split` or `off` |
| Do not read PlayStation controllers directly | | `VICTYX_DUALSENSE=0` |

**No trigger effects or light bar?** Look for `SDL3.dll` in `bin\`. With that file, SDL reads the controller instead and the effects are lost. Remove it if you only use a PlayStation controller. The log says which one is in use: `PlayStation pad active:` is VIctyx's own reader, `host pads: from SDL` is SDL.

## 3. Other controllers (Switch Pro, 8BitDo, generic Bluetooth and USB)

Without extra files VIctyx sees Xbox controllers, controllers that act as one, and PlayStation controllers. Others need **SDL3**, which VIctyx does not ship:

1. Download `SDL3-<version>-win32-x64.zip`, version 3.4 or newer, from the [SDL releases](https://github.com/libsdl-org/SDL/releases).
2. Put only **`SDL3.dll`** into **`bin\`**, beside `victyx-engine.exe`. To keep it elsewhere, set `VICTYX_SDL_PATH` to that folder.
3. Close Steam, DS4Windows and BetterJoy, then start the game. The log says `host pads: from SDL` and `host pads: connected: <name>`.

A PlayStation controller read by SDL may get Xbox prompts. Set `VICTYX_PROMPTS=playstation` to change that.

**Steam Controller (2026):** exit Steam and use SDL as above. The sticks, D-pad and face buttons work.

### Nintendo controllers

A Switch Pro controller, or both Joy-Cons paired with Windows over Bluetooth, gets Nintendo prompts by itself with `SDL3.dll`. Single Joy-Cons do not. If a receiver or streaming app hides what the controller is, set **Button icons** to Nintendo.

Buttons go **by position**: the bottom button is Xbox A, which a Nintendo controller prints as B. The Nintendo prompts account for that.

To go **by printed letter** instead, set `VICTYX_PROMPTS=xbox` and give SDL a mapping with A/B and X/Y swapped. For the Switch Pro controller, put one of these under **Extra settings**, as a single line.

Bluetooth:

```text
SDL_GAMECONTROLLERCONFIG=0500b7e67e0500000920000000006803,Nintendo Switch Pro Controller,a:b1,b:b0,back:b4,dpdown:h0.4,dpleft:h0.8,dpright:h0.2,dpup:h0.1,guide:b5,leftshoulder:b9,leftstick:b7,lefttrigger:a4,leftx:a0,lefty:a1,rightshoulder:b10,rightstick:b8,righttrigger:a5,rightx:a2,righty:a3,start:b6,x:b3,y:b2,misc1:b11,
```

USB:

```text
SDL_GAMECONTROLLERCONFIG=0300b7e67e0500000920000000006803,Nintendo Switch Pro Controller,a:b1,b:b0,back:b4,dpdown:h0.4,dpleft:h0.8,dpright:h0.2,dpup:h0.1,guide:b5,leftshoulder:b9,leftstick:b7,lefttrigger:a4,leftx:a0,lefty:a1,rightshoulder:b10,rightstick:b8,righttrigger:a5,rightx:a2,righty:a3,start:b6,x:b3,y:b2,misc1:b11,
```

Other controllers have their own id (the first field). Take that controller's SDL mapping and swap the same four entries.

## 4. Mods (`.dll` and `.asi`)

VIctyx loads `.dll` and `.asi` mods itself at the start. They are programs with full access to your PC, so use only ones you trust.

1. Make a folder named **`mods`** beside `VIctyx.exe`.
2. Put the mod's `.dll` or `.asi` in it.

VIctyx also looks in `bin\mods` and `%LOCALAPPDATA%\victyx\mods`.

- **To start without mods:** `VICTYX_NO_MODS=1`.
- **ViceHook:** if `ViceHook.dll` is in the folder, it loads every `.asi` beside it, and VIctyx leaves those to it. Put an `.asi` that VIctyx should load in another of the folders above.
- **Z-ROX:** `VICTYX_TRAINER=1` keeps controller presses in its menu from reaching the game.

On Linux, `%LOCALAPPDATA%` is inside the Wine prefix (`~/.local/share/victyx/pfx` with `linux/run.sh`). To share mods between prefixes, link `drive_c/users/steamuser/AppData/Local/victyx/mods` in each one to the same folder. If that folder is outside your home directory, add it to `PRESSURE_VESSEL_FILESYSTEMS_RW`.
