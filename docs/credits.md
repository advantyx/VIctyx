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

- **iceboerg00/larp-amd** and **VGLALALA/ReVictory-RDNA3:** Radeon work.
- **GIMZZY's larp:** the 16-bit interpolation fix and the benchmark route.
- **skuza-oss/vodka** and its Radeon port: the busiest-thread reading, among others.
- **sov87/larp-weather-fix** and **lowbit/ps5-gta6-weather:** the weather fix ([weather.md](weather.md)).
- **MrEikka/jaxe:** the first Intel XeSS frame generation in a layer for this game.
- **Androtim/MiniXS:** when a rebuilt ray tracing structure takes its slots.
- **SASKOMANDO (SAS CNF LARP LAUNCHER) and moistman7:** the limit on fast camera turns that shortens motion vectors.
- **Edynu/larp-amd-rdna** and **larp-amd-21x9-custom:** copying shared tails in shaders, for Radeon cards.
- **RicerBoy/DropItLikeItsHot:** buffers sent up again as one snapshot with their check.
- **larpcity-neo:** shader preparation below the title's own threads.
- **OceanDrive, jaxe, larpcity-neo, Mandy** and **SousaTrashBin/larp:** named in the source where they are used.

## Add-ons

- **[truekeys](https://github.com/FiveNine/truekeys)** by FiveNine: full keyboard and mouse controls.
- **NVIDIA DLSS** and **AMD FidelityFX** are their makers' own files, under their own licenses.

The licenses of the libraries inside the engine come with each release, in its `licenses` folder.
