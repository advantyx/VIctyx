# Credits

VIctyx is a modified version of other people's free software, and most of the engine is their work. It is changed and
published under the same license, GPL-3.0-or-later. What VIctyx changed, from December 2026 on, is in the
[engine notes](victyx-engine-notes.md).

## What it is built on

- **[VIctory](https://github.com/Marvisak/VIctory)** by Marvisak and contributors: where all of these projects began.
- **CNF's larp:** the engine LarpCity started from.
- **[LarpCity](https://github.com/larpcity/larp)** and its contributors (also published as gamingwithhomie/larp): the
  engine VIctyx started from, with its replacement shaders, its Radeon work and its documentation.
- **[Darner](https://github.com/tyr0nsur/Darner)** and contributors: DualSense support, button prompts, the NVIDIA
  shader heap setting, HDR10, AMD fixes, phone audio and the direct mouse camera.
- **[XCL](https://github.com/ivall/xcl)** by ivall and contributors: a reference for how the console behaves.

## LarpCity's contributors

As LarpCity credits them:

- **Review, GPU, shaders, memory and stability:** vanya890, ZerefDragnee1l, Kal0s-design, weidana678-star, snakeed,
  erdtreefaithful, yyc160, kadiratesdev, ambrosia-works, Lakanya, smacket-dev, prikhi, SteamEngineAmur, ExzoTikStyle,
  unluckiestly, mikakod, az1111mb, HolyRoses, DriifterSelf, Logan1h, iws322112, rtho782, kirksw, talfour, Sans0001010,
  owsware, Bud-Open, Mitto.
- **AMD:** Dyll-Dot, Skilletz-ttv, Spo7ty, iceboerg00 (larp-amd), Bov3rs (larp-amd), Zelbrad (VIda-LARP),
  StormicK and MrStuffnStuff (larp-amd-linux).
- **Linux, SteamOS and Proton:** cadae, r32601366.
- **Controls, ultrawide, interface and translations:** greedtv92, IndianStalker, Kassadd, 860776819, Logard0, Lynat1k,
  Wraithstalker90, H-Bole, Magn-coder, SheppardX, Omnicrash, compl3xity1337.

## Ideas and fixes from other projects

Written anew for VIctyx unless the source file says it is ported:

- **iceboerg00/larp-amd** and **VGLALALA/ReVictory-RDNA3:** Radeon work; larp-amd 4.7's choice to give the samplers the title's second level bias by default.
- **GIMZZY's larp:** the 16-bit interpolation fix and the benchmark route.
- **skuza-oss/vodka** and its Radeon port: the busiest-thread reading, upload memory made ahead, reused read buffers
  and the memory limit on shader compiling, among others.
- **MorizBrasco/amer:** streaming budgets and texture heaps for 6 GB cards.
- **larp-more-better:** the game's counter loops as single locked adds, more batch contexts for its parallel loops,
  shadow draws that wait for their shader.
- **motherforge/mothercore** and **larpcity/larpcity-neo:** fewer locks and barriers where command lists and texture
  slots are made; objects and pipelines a command list already keeps found without a lock; and, by rick, the lists'
  constants and indirect-argument buffers handed on to the next list instead of kept by each. From Mothercore 0.2.3, the system heap
  for the engine's own memory on PCs with less than 24 GB.
- **larp-on-arc** (Lima Stanier): game saves written on a thread of their own instead of the game's, constant views of
  0 bytes made null views, and the sun shadow tracer's tile decided from the whole console wave.
- **larp-amd-fix/larp-amd** (4.7.4): building windows that no longer flicker at night (by TheDragonClaw-dev, from
  larpcity/larp pull request 5243).
- **larpcity-neo:** a gamepad's state cleared when a reading is not a gamepad's.
- **recompdev/tequila:** faster loads in shadow rays, and rules for CPUs with fast and slow cores.
- **RicerBoy/DropItLikeItsHot:** the culling passes that must never be skipped, and buffers sent up again as one snapshot with their check.
- **BosequiousBohai/Native-Runtime-AMD:** frames shown from a graphics queue of their own, lane masks simplified by the program's own branches, and the game
  scheduling class for the submitting thread.
- **LivingPrism/LivingPrism:** memory barriers only where a write needs them, and constants
  at computed addresses read a row at a time.
- **DelusionalWizard/Delusion:** hair counted in the sun-shadow tiles at the low setting.
- **oplite/OP-lite:** buffers that keep what the first shader to write them stored, and leaf-shaped sun shadows.
- **VIBox:** the tile word in three ray-traced shadow programs taken from the lane that wrote it (first in Delusion).
- **sov87/larp-weather-fix** and **lowbit/ps5-gta6-weather:** the weather fix ([weather.md](weather.md)).
- **nogueiraaaabb/aura** and **ka1qux/clancy-larp:** memory budgets for 6 and 8 GB cards.
- **Mandy:** fewer decompression workers on cards of 8 GB or less, the indirect argument clamp made at start, the one-instruction wrap of a shifted view offset, one texture upload arena made at a time (with Tweek), and the launcher's settings written even while another program holds the file for a moment.
- **ka1qux/clancy-larp:** rays that go nowhere or past any structure left untraced.
- **MrEikka/jaxe:** the first Intel XeSS frame generation in a layer for this game, and refreshes of host copies that pass over 2 MiB chunks nothing was written in ([`VICTYX_COLD_SKIP`](environment-variables.md)), and the FSR runtime kept across the title's frame resets instead of made again.
- **MrEikka/jaxe** and **cool_fox:** compute programs' buffer and texture reads at one address for the whole wave kept in scalar registers (cool_fox's idea, jaxe's version), and the card's own bit-field extract for a field set at run time.
- **egemego (larpcity/larp):** shader constants bound directly, not looked up through descriptor lists.
- **Androtim/MiniXS:** when a rebuilt ray tracing structure takes its slots, and the bounds of directly bound constants.
- **SASKOMANDO (SAS CNF LARP LAUNCHER) and moistman7:** the limit on fast camera turns that shortens motion vectors.
- **molodayamama** and **topangag (larpcity/larp):** only changed bytes sent to the card, and shorter waits round copies.
- **pasamert24 (larpcity/larp):** the game's threads spread over both dies of a two-die X3D CPU.
- **UlisesVoxer**, **vezlin1** and **snakeed (larpcity/larp):** cheaper reads for ray tracing, structures built for fast rays, and reused copy buffers.
- **arismoko** and **hol0slic3r (larpcity/larp):** cheaper sound decoding and mixing.
- **conewaffler (larpcity/larp):** one lighting shader that ran out of registers on Radeon cards.
- **Edynu/larp-amd-rdna** and **larp-amd-21x9-custom:** copying shared tails in shaders, for Radeon cards.
- **[VIctory-MA](https://github.com/MahanYTT/VIctory-MA)** by MahanYTT: its reworked versions of 67 of the hand-written replacement shaders.
- **[VILauncher](https://github.com/dazacode/vilauncher)** by dazacode: the launcher's mods tab, checks before a start, session records, storage panel, save checkpoints and own presets follow its player-side features (ideas only; none of its code).
- **[Keystone](https://github.com/dazacode/keystone)** by dazacode: the engine loads Keystone's boot folder (`LARP_MODS_DIR`) as its `prepare` hands it over.
- **OceanDrive, jaxe, larpcity-neo, Mandy** and **SousaTrashBin/larp:** named in the source where they are used.

## Add-ons

- **[truekeys](https://github.com/FiveNine/truekeys)** by FiveNine: full keyboard and mouse controls.
- **NVIDIA DLSS** and **AMD FidelityFX** are their makers' own files, under their own licenses.

The licenses of the libraries inside the engine come with each release, in its `licenses` folder.
