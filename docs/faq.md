# Questions

### Is ray tracing on? At what size does the game render?

Yes, by default. The window size fits your screen: up to 4K with the Series X profile, up to 1080p with Series S. The
upscaler renders smaller than that and sharpens it up. **Ray tracing off**, **Window size** and **Render size** are under
**Main**.

### Which hardware has been tested?

One PC: Windows 10, a Radeon RX 7900 XTX, a Ryzen 7 9800X3D and 32 GB of RAM. Everything else, NVIDIA, Intel and Linux
included, is untested with VIctyx.

### How do I play full screen?

**Alt+Enter** in the game, or **Borderless full screen** under **Display and controls**. It is on from the first start, and faster than a window as large as your screen.

### What are F9 and F10?

F9 shows the performance panel: small, medium, large, off. F10 opens the settings menu, with a pad, the keyboard or the
mouse. After the first start, the game's settings are also in the launcher under **Picture** and **Graphics**.

### How do I get DLSS, or full keyboard and mouse controls?

Install **AMD FSR**, **NVIDIA DLSS**, **Intel XeSS frame generation** or **truekeys** under **Add-ons** in the launcher.

### Why do I have to wait at the title screen?

Shaders are prepared before the game takes input. That happens once, and again after a driver update or a version that
changes the shader translator. On a later start a short wait is normal.

On NVIDIA, a long wait at every start usually means the shader heap is too small:
[setup, NVIDIA](setup-and-quickstart.md#nvidia-the-shader-heap).

### It crashes after some minutes, or the frame rate drops and stays low

Video memory is likely full. The large F9 panel shows it. Use the Low memory or 8 GB card preset, lower **Texture quality**, and
close browsers and overlays. [Troubleshooting](troubleshooting-and-crashes.md) has the rest.

### My frame rate is 30 and never in between

On a 60 Hz screen without variable refresh, anything under 60 shows as 30. Also check **Frame-rate cap** under **Main**.

### Where are my saves? How do I reset the settings?

**Open data folder** in the launcher. Saves are in `data\7952987A` there; `cache` can be deleted and is made again, which
means preparing every shader again. To reset the game's settings, close the game and move `data\7952987A\settings.ini`
elsewhere.

### My copied save started a new game

The folder to copy from has both `saves` and `storage` in it:
[saves from another program](setup-and-quickstart.md#5-saves-from-another-program).

### Textures stay blurry for a while after loading

They are read from the game's drive. An SSD helps, and so does a first drive through an area, after which they are cached.

### Does VIctyx connect to the internet?

The launcher asks GitHub for the list of VIctyx releases each time it opens. Turn that off with **Check for updates
automatically** on the **Updates** tab. It downloads something only when you press **Update**, or **Install** under **Add-ons**,
or after you turn on **Install updates automatically**. Nothing about you is sent, and the game's own connections are blocked. With NVIDIA's frame
generation on, NVIDIA's own Streamline files may connect to NVIDIA.

### What if I don't trust a prebuilt program?

Build it: [VICTYX.md](../VICTYX.md#building-from-source) has the two commands.
