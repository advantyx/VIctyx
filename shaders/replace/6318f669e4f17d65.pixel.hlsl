// 6318f669e4f17d65, pixel: the final picture's full-screen pass with the title's motion blur on, its
// default. It is the pass's other program, 7c649c422f6208e4 (motion blur off), but for one stretch: it
// also samples table B +0x140 and puts it over the colour of B +0x4c0. So it is that file's source with
// MOTION_BLUR_COMPOSITE defined, and a change to one is a change to both. The console addresses cited
// there are the other program's. The two programs' equivalence but for the stretch, and the stretch
// itself, are Mandy's reading (underlight3d, GPL-3.0-or-later).
#define MOTION_BLUR_COMPOSITE
// (Named here too: the build reads this file's own lines for the heap layouts to compile.)
#include "view_heap_layout.hlsli"
#include "7c649c422f6208e4.pixel.hlsl"
