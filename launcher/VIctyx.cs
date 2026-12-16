// VIctyx launcher: one window that picks the settings and starts the game through victyx-engine.exe.
// Built by launcher\build.ps1 into VIctyx.exe (.NET Framework 4.8, part of Windows 10 and 11).
// Written in C# 5 so the compiler that ships with Windows builds it too.
//
// Command line (for checks): --state <file>  --pretend "ram=32;vram=8;card=Name;display=1920x1080"
//                            --print <file>   (writes what Launch would start, starts nothing)
//                            --picture <png>  (draws the window to a picture, shows nothing; --height <px>,
//                             --width <px>, --scale 1 (scaled with the window), --scroll <px>, --tab "<name>;<name>", --open "<group>;<group>")
//                            --report <zip>   (writes the report the Save report button would)
//                            --mod-check "<id>:<step>;..." --said <file>  (Get mods' install, update, off, on and remove,
//                             with --mods-feed <file>, --mod-releases <folder>, --mod-files <folder>; steps run in turn)
//                            --checkpoint <file>, --put-back <zip>  (as Make one now and Put back would, without
//                             asking; the checkpoint made, or what the note says, written to the file / --said <file>)
//                            --go 1           (presses Launch once the window is up)
//                            --install <add-on>, --remove <add-on>  (as its button would; with --said <file> for
//                             the answer and --source <address> to take the files from there)
//                            --icon <ico>     (writes the icon; build.ps1 uses it)
//                            --newer <file>   (writes what the Updates tab would offer; with --releases <json> for GitHub's answer)
//                            --uninstall 1    (removes this copy: Setup.cs, with options of its own)

using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.Globalization;
using System.IO;
using System.IO.Compression;
using System.Linq;
using System.Reflection;
using System.Runtime.InteropServices;
using System.Text;
using System.Text.RegularExpressions;
using System.Web.Script.Serialization;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Input;
using System.Windows.Markup;
using System.Windows.Media;
using System.Windows.Media.Imaging;
using System.Windows.Shapes;
using System.Windows.Threading;
using Microsoft.Win32;

namespace VIctyx
{
    static class Program
    {
        [STAThread]
        static int Main(string[] args)
        {
            var app = new Application();
            app.ShutdownMode = ShutdownMode.OnMainWindowClose;
            try { return Setup.Asked(args) ? new Setup(args).Run(app) : new Launcher(args).Run(app); }
            catch (Exception e)
            {
                MessageBox.Show(e.ToString(), "VIctyx", MessageBoxButton.OK, MessageBoxImage.Error);
                return 1;
            }
        }
    }

    class Pc
    {
        public int Ram;
        public string Card = "";
        public int Vram;
        public int Width;
        public int Height;
        public int Threads;
    }

    class Preset
    {
        public string Key, Title, Tag, Text;
        public Dictionary<string, int> Set;
        public Preset(string key, string title, string tag, string text, Dictionary<string, int> set)
        {
            Key = key; Title = title; Tag = tag; Text = text; Set = set;
        }
    }

    partial class Launcher
    {
        static readonly string[] WindowSizes = { "Automatic", "3840x2160", "2560x1440", "1920x1080", "1664x936", "1280x720" };
        static readonly string[] ScaleValues = { "", "1", "0.77", "0.667", "0.58", "0.5", "0.333" };
        static readonly CultureInfo Inv = CultureInfo.InvariantCulture;

        readonly Dictionary<string, string> opts = new Dictionary<string, string>();
        Window window;
        readonly Dictionary<string, CheckBox> checks = new Dictionary<string, CheckBox>();
        readonly Dictionary<string, ComboBox> picks = new Dictionary<string, ComboBox>();
        readonly Dictionary<string, FrameworkElement> rows = new Dictionary<string, FrameworkElement>();
        readonly Dictionary<string, RadioButton> presetButtons = new Dictionary<string, RadioButton>();
        readonly List<Preset> presets = new List<Preset>();
        readonly Dictionary<string, Border> chips = new Dictionary<string, Border>();
        TextBox gameBox, savesBox, dataBox, sens, stream, card, more;
        bool loading = true;
        string problem = "";
        Pc pc;
        string adviceLine = "", advicePreset = "Best";
        bool adviceWarn;
        readonly string root, victyx, binDir, stateFile;
        Process started;
        DispatcherTimer watch;
        DateTime startedAt;
        string logFile = "";
        StackPanel heapSlot;
        Grid trueKeysRow;

        public Launcher(string[] args)
        {
            for (int i = 0; i + 1 < args.Length; i += 2)
                if (args[i].StartsWith("--")) opts[args[i].Substring(2)] = args[i + 1];
            root = AppDomain.CurrentDomain.BaseDirectory.TrimEnd('\\');
            victyx = "";
            foreach (var dir in new[] { System.IO.Path.Combine(root, "bin"), System.IO.Path.Combine(root, @"target\release") })
                if (File.Exists(System.IO.Path.Combine(dir, "victyx-engine.exe"))) { victyx = System.IO.Path.Combine(dir, "victyx-engine.exe"); break; }
            binDir = victyx != "" ? System.IO.Path.GetDirectoryName(victyx) : System.IO.Path.Combine(root, "bin");
            stateFile = opts.ContainsKey("state") ? opts["state"]
                : System.IO.Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData), @"VIctyx\VIctyx.json");
        }

        // --- This PC (read only) ---------------------------------------------------------------------------
        [DllImport("kernel32.dll")] static extern bool GetPhysicallyInstalledSystemMemory(out long kilobytes);

        [StructLayout(LayoutKind.Sequential, CharSet = CharSet.Unicode)]
        struct DEVMODE
        {
            [MarshalAs(UnmanagedType.ByValTStr, SizeConst = 32)] public string dmDeviceName;
            public short dmSpecVersion, dmDriverVersion, dmSize, dmDriverExtra;
            public int dmFields, dmPositionX, dmPositionY, dmDisplayOrientation, dmDisplayFixedOutput;
            public short dmColor, dmDuplex, dmYResolution, dmTTOption, dmCollate;
            [MarshalAs(UnmanagedType.ByValTStr, SizeConst = 32)] public string dmFormName;
            public short dmLogPixels;
            public int dmBitsPerPel, dmPelsWidth, dmPelsHeight, dmDisplayFlags, dmDisplayFrequency;
            public int dmICMMethod, dmICMIntent, dmMediaType, dmDitherType, dmReserved1, dmReserved2, dmPanningWidth, dmPanningHeight;
        }
        [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern bool EnumDisplaySettings(string device, int mode, ref DEVMODE devMode);

        Pc ReadPc()
        {
            var p = new Pc();
            if (opts.ContainsKey("pretend"))
            {
                foreach (var kv in opts["pretend"].Split(';'))
                {
                    var two = kv.Split(new[] { '=' }, 2);
                    if (two.Length < 2) continue;
                    var v = two[1].Trim();
                    switch (two[0].Trim())
                    {
                        case "ram": p.Ram = int.Parse(v); break;
                        case "vram": p.Vram = int.Parse(v); break;
                        case "card": p.Card = v; break;
                        case "threads": p.Threads = int.Parse(v); break;
                        case "display":
                            var wh = v.Split('x');
                            p.Width = int.Parse(wh[0]); p.Height = int.Parse(wh[1]); break;
                    }
                }
                return p;
            }
            try { long kb; if (GetPhysicallyInstalledSystemMemory(out kb)) p.Ram = (int)Math.Ceiling(kb / 1048576.0); } catch { }
            p.Threads = Environment.ProcessorCount;
            try
            {
                // The card with the most memory of its own, from its driver's registry key.
                using (var cls = Registry.LocalMachine.OpenSubKey(@"SYSTEM\CurrentControlSet\Control\Class\{4d36e968-e325-11ce-bfc1-08002be10318}"))
                {
                    long most = 0;
                    foreach (var name in cls.GetSubKeyNames())
                    {
                        if (!Regex.IsMatch(name, @"^\d{4}$")) continue;
                        try
                        {
                            using (var k = cls.OpenSubKey(name))
                            {
                                var q = k.GetValue("HardwareInformation.qwMemorySize");
                                long bytes = 0;
                                if (q is long) bytes = (long)q;
                                else if (q is byte[] && ((byte[])q).Length >= 8) bytes = BitConverter.ToInt64((byte[])q, 0);
                                if (bytes > most)
                                {
                                    most = bytes;
                                    p.Card = Convert.ToString(k.GetValue("DriverDesc") ?? "");
                                    p.Vram = (int)Math.Round(bytes / 1073741824.0);
                                }
                            }
                        }
                        catch { }
                    }
                }
            }
            catch { }
            try
            {
                var dm = new DEVMODE();
                dm.dmSize = (short)Marshal.SizeOf(typeof(DEVMODE));
                if (EnumDisplaySettings(null, -1, ref dm)) { p.Width = dm.dmPelsWidth; p.Height = dm.dmPelsHeight; }
            }
            catch { }
            return p;
        }

        void Advise()
        {
            var say = new List<string>();
            var what = new List<string>();
            if (pc.Ram > 0) what.Add(pc.Ram + " GB RAM");
            if (pc.Card != "") what.Add(pc.Card + (pc.Vram > 0 ? " (" + pc.Vram + " GB)" : ""));
            if (pc.Width > 0) what.Add(pc.Width + "x" + pc.Height);
            if (what.Count > 0) say.Add(string.Join("  ·  ", what) + ".");
            if (pc.Ram > 0 && pc.Ram < 24) { advicePreset = "Memory"; adviceWarn = true; say.Add("Under 24 GB RAM: close other programs."); }
            if (pc.Vram > 0 && pc.Vram < 7) { advicePreset = "Small"; adviceWarn = true; say.Add("Under 8 GB of video memory: likely to run out."); }
            else if (pc.Vram > 0 && pc.Vram < 10) { advicePreset = "Small"; say.Add("Use the 8 GB card preset."); }
            else if (pc.Vram > 0 && pc.Vram < 14) { if (advicePreset == "Best") advicePreset = "Memory"; say.Add("Use the Low memory preset."); }
            if (pc.Card != "" && !Regex.IsMatch(pc.Card, "Radeon|AMD|GeForce|NVIDIA")) { adviceWarn = true; say.Add("Untested graphics card."); }
            if (SmallCpu()) say.Add(pc.Threads + "-thread CPU: 6-core fix on.");
            if (TooOldCard()) { adviceWarn = true; say.Add("Unsupported card: no mesh shaders."); }
            else if (NoRtCard()) say.Add("No ray tracing hardware: expect low frame rates.");
            if (SchedulingOff()) say.Add("Hardware-accelerated GPU scheduling is off (Windows Settings > Display > Graphics). Turning it on can smooth frame pacing.");
            adviceLine = string.Join(" ", say);
        }

        // A CPU of 12 threads or fewer: where the ports for 6-core PCs were measured.
        bool Nvidia() { return pc.Card != "" && Regex.IsMatch(pc.Card, "GeForce|NVIDIA|Quadro"); }

        bool SmallCpu() { return pc.Threads > 0 && pc.Threads <= 12; }

        // A card with no DirectX ray tracing that can still start the game, by its name: the GeForce GTX 16 series.
        bool NoRtCard() { return pc.Card != "" && Regex.IsMatch(pc.Card, @"GTX\s*16\d\d", RegexOptions.IgnoreCase); }

        // A card with no mesh shaders, which the engine refuses: GeForce GTX before the 16 series, Radeon RX 400 to
        // 5000 and Vega.
        bool TooOldCard() { return pc.Card != "" && !NoRtCard() && Regex.IsMatch(pc.Card, @"GTX\s*\d|RX\s*[45]\d{2,3}\b|Vega\s*\d|Radeon\s*VII", RegexOptions.IgnoreCase); }

        // First start: the options for other hardware this PC is of the kind of ([For other hardware]).
        void OtherHardware()
        {
            if (NoRtCard()) checks["NoRt"].IsChecked = true;
            if (NoRtCard()) { presetButtons[advicePreset].IsChecked = true; Update(); }
        }

        // Whether Windows' hardware-accelerated GPU scheduling was turned off on purpose (HwSchMode 1; 2 is on,
        // no value is the system's default). Read only. After Mandy's launcher check (leonida/mandy).
        bool SchedulingOff()
        {
            if (opts.ContainsKey("pretend")) return opts["pretend"].Contains("hags=off");
            try
            {
                using (var k = Registry.LocalMachine.OpenSubKey(@"SYSTEM\CurrentControlSet\Control\GraphicsDrivers"))
                {
                    var v = k == null ? null : k.GetValue("HwSchMode");
                    return v is int && (int)v == 1;
                }
            }
            catch { return false; }
        }

        // NVIDIA's shader heap: the driver keeps compiled pipelines in 512 MB unless a profile for the game
        // raises it; the game makes tens of thousands, so a small heap compiles some again while playing.
        // The row reads it (victyx-engine.exe nv-profile, no rights needed) and its button raises it to 1 GB, or 2 GB
        // on cards over 8 GB, through Windows' Administrator prompt. Nothing is changed without the click.
        // (Mandy's launcher raises it before Play; here the player asks for it.)
        void HeapRow(StackPanel sec)
        {
            if (victyx == "" || !Nvidia()) return;
            int mb = pc.Vram > 8 ? 2048 : 1024;
            var button = new Button { Style = (Style)window.FindResource("Ghost"), Content = "Raise to " + (mb / 1024) + " GB", Height = 30, Visibility = Visibility.Collapsed };
            var row = Option(sec, null, "NVIDIA shader heap", "Checking…", button);
            var said = (TextBlock)((StackPanel)row.Children[0]).Children[1];
            Action check = null;
            check = delegate { ReadHeap(said, button, mb); };
            button.Click += delegate
            {
                try
                {
                    var p = Process.Start(new ProcessStartInfo { FileName = victyx, Arguments = "nv-profile --mb " + mb, Verb = "runas", UseShellExecute = true, WindowStyle = ProcessWindowStyle.Hidden, WorkingDirectory = binDir });
                    said.Text = "Raising…";
                    if (p != null) { p.EnableRaisingEvents = true; p.Exited += delegate { window.Dispatcher.BeginInvoke(check); }; }
                }
                catch (System.ComponentModel.Win32Exception) { said.Text = "Not changed: no administrator rights."; }
            };
            check();
        }

        void ReadHeap(TextBlock said, Button button, int mb)
        {
            System.Threading.ThreadPool.QueueUserWorkItem(delegate
            {
                var text = "";
                try
                {
                    var psi = new ProcessStartInfo { FileName = victyx, Arguments = "nv-profile", UseShellExecute = false, RedirectStandardOutput = true, RedirectStandardError = true, CreateNoWindow = true, WorkingDirectory = binDir };
                    using (var p = Process.Start(psi)) { text = p.StandardOutput.ReadToEnd(); p.WaitForExit(15000); }
                }
                catch (Exception) { }
                var now = HeapMb(text);
                window.Dispatcher.BeginInvoke((Action)delegate
                {
                    if (now < 0) { said.Text = "Unknown (older driver?)."; button.Visibility = Visibility.Collapsed; return; }
                    said.Text = now >= mb ? now + " MB." : now + " MB. Raising it reduces stutter (needs administrator).";
                    button.Visibility = now >= mb ? Visibility.Collapsed : Visibility.Visible;
                });
            });
        }

        // The heap in MB from nv-profile's lines (the smallest the game's names get), 512 when none raises it,
        // -1 when the output says nothing of it.
        internal static int HeapMb(string text)
        {
            int least = int.MaxValue;
            foreach (Match m in Regex.Matches(text, @"shader heap (\d+) MiB")) least = Math.Min(least, int.Parse(m.Groups[1].Value));
            if (Regex.IsMatch(text, @"shader heap not set")) least = Math.Min(least, 512);
            return least == int.MaxValue ? -1 : least;
        }

        // The largest listed window size that fits this display; 0 when the display takes 4K or is unknown.
        int DisplayFit(bool seriesS)
        {
            if (pc.Width <= 0 || pc.Height <= 0) return 0;
            int own = seriesS ? 3 : 1;
            for (int i = 1; i < WindowSizes.Length; i++)
            {
                var wh = WindowSizes[i].Split('x');
                if (int.Parse(wh[0]) <= pc.Width && int.Parse(wh[1]) <= pc.Height) return i <= own ? 0 : i;
            }
            return WindowSizes.Length - 1;
        }

        // --- Building blocks -----------------------------------------------------------------------------
        Brush B(string key) { return (Brush)window.FindResource(key); }
        T Find<T>(string name) where T : class { return window.FindName(name) as T; }

        TextBlock Text(string text, double size, string brush, bool bold)
        {
            var t = new TextBlock { Text = text, FontSize = size, Foreground = B(brush), TextWrapping = TextWrapping.Wrap };
            if (bold) t.FontWeight = FontWeights.SemiBold;
            return t;
        }

        // The options are in pages, one shown at a time, each with a tab above them.
        StackPanel page;
        readonly Dictionary<string, RadioButton> tabs = new Dictionary<string, RadioButton>();

        void Page(string title)
        {
            var own = new StackPanel { Visibility = tabs.Count == 0 ? Visibility.Visible : Visibility.Collapsed };
            var holder = Find<StackPanel>("Options");
            holder.Children.Add(own);
            var tab = new RadioButton { Style = (Style)window.FindResource("Tab"), GroupName = "page", Content = title, IsChecked = tabs.Count == 0 };
            tab.Checked += delegate
            {
                foreach (UIElement other in holder.Children) other.Visibility = other == own ? Visibility.Visible : Visibility.Collapsed;
                Find<ScrollViewer>("OptionsScroll").ScrollToTop();
            };
            Find<StackPanel>("Tabs").Children.Add(tab);
            tabs[title] = tab;
            page = own;
        }

        // A dot on a tab, and what it is for; "" takes it away.
        void Badge(string title, string why)
        {
            var tab = tabs[title];
            tab.Tag = why == "" ? null : "new";
            tab.ToolTip = why == "" ? null : why;
            System.Windows.Automation.AutomationProperties.SetName(tab, why == "" ? title : title + ": " + why);
        }

        // (No title: a card alone.)
        StackPanel Section(string title)
        {
            var panel = page;
            if (title != null)
            {
                var head = Text(title, 13, "Dim", true);
                head.Margin = new Thickness(4, 10, 0, 8);
                panel.Children.Add(head);
            }
            var cardBorder = new Border { CornerRadius = new CornerRadius(6), Background = B("Card"), Padding = new Thickness(16, 4, 16, 4), Margin = new Thickness(0, 0, 0, 8) };
            var stack = new StackPanel();
            cardBorder.Child = stack;
            panel.Children.Add(cardBorder);
            return stack;
        }

        // A group that opens on a click. `fill` makes its rows the first time it opens (long lists).
        StackPanel Group(StackPanel stack, string title, string blurb, Action<StackPanel> fill)
        {
            var arrow = new Polyline { Points = new PointCollection { new Point(0, 0), new Point(5, 5), new Point(0, 10) }, Stroke = B("Dim"), StrokeThickness = 1.8, VerticalAlignment = VerticalAlignment.Center, Margin = new Thickness(0, 0, 4, 0), RenderTransformOrigin = new Point(0.5, 0.5) };
            var head = Option(stack, null, title, blurb, arrow);
            head.Cursor = Cursors.Hand;
            var body = new StackPanel { Visibility = Visibility.Collapsed, Margin = new Thickness(14, 0, 0, 6) };
            stack.Children.Add(body);
            var filled = fill == null;
            Action toggle = delegate
            {
                var open = body.Visibility != Visibility.Visible;
                if (open && !filled) { filled = true; fill(body); }
                body.Visibility = open ? Visibility.Visible : Visibility.Collapsed;
                arrow.RenderTransform = new RotateTransform(open ? 90 : 0);
            };
            head.MouseLeftButtonUp += delegate { toggle(); };
            groups[title] = toggle;
            return body;
        }
        readonly Dictionary<string, Action> groups = new Dictionary<string, Action>();

        // --- The game's own settings (settings.ini, the F10 menu's file) --------------------------------------
        internal class GameSetting { public string Section, Key, Title, Text, Value; public List<string> Values = new List<string>(); }

        // The file says each setting itself: "; Title. What it does.", "; Values: a, b. Takes effect ...", "key = value".
        internal static List<GameSetting> GameSettingsIn(IEnumerable<string> lines)
        {
            var found = new List<GameSetting>();
            var section = ""; var said = new List<string>();
            foreach (var raw in lines)
            {
                var line = raw.Trim();
                if (line == "") { said.Clear(); continue; }
                if (line[0] == ';' || line[0] == '#') { said.Add(line.Substring(1).Trim()); continue; }
                var head = Regex.Match(line, @"^\[(.+)\]$");
                if (head.Success) { section = head.Groups[1].Value; said.Clear(); continue; }
                var kv = Regex.Match(line, @"^([A-Za-z0-9_]+)\s*=\s*(.*)$");
                if (!kv.Success) { said.Clear(); continue; }
                var values = said.FirstOrDefault(x => x.StartsWith("Values: "));
                var about = said.FirstOrDefault(x => !x.StartsWith("Values: "));
                said.Clear();
                if (values == null || about == null) continue;
                var s = new GameSetting { Section = section, Key = kv.Groups[1].Value, Value = kv.Groups[2].Value.Trim() };
                var dot = about.IndexOf(". ", StringComparison.Ordinal);
                s.Title = dot < 0 ? about.TrimEnd('.') : about.Substring(0, dot);
                s.Text = dot < 0 ? "" : about.Substring(dot + 2);
                var end = values.IndexOf(". Takes", StringComparison.Ordinal);
                foreach (var v in (end < 0 ? values.Substring(8) : values.Substring(8, end - 8)).Split(new[] { ", " }, StringSplitOptions.RemoveEmptyEntries))
                {
                    var range = Regex.Match(v, @"^(\d+) to (\d+)$");
                    if (range.Success) for (int i = int.Parse(range.Groups[1].Value); i <= int.Parse(range.Groups[2].Value); i++) s.Values.Add(i.ToString(Inv));
                    else if (!v.StartsWith("a ")) s.Values.Add(Regex.Replace(v, @" \(.*\)$", ""));
                }
                if (s.Values.Count > 1) found.Add(s);
            }
            return found;
        }

        // The file's text with `key` at `value`: that one line changed, every other kept as it is.
        internal static string GameSettingPut(string text, string key, string value)
        {
            return new Regex(@"^([ \t]*" + Regex.Escape(key) + @"[ \t]*=)[^\r\n]*", RegexOptions.Multiline).Replace(text, m => m.Groups[1].Value + " " + value, 1);
        }

        string GameSettingsFile() { return System.IO.Path.Combine(DataDir(), @"data\7952987A\settings.ini"); }

        // (Settings this window has its own control for are left out: what it sets wins over the file.)
        static readonly string[] OwnRows = { "resolution", "frame_rate", "upscaler", "upscaler_mode", "frame_generation", "texture_detail", "antilag2" };

        // The quality settings by what they are about: the first kind whose words a key has.
        static readonly string[][] Kinds = {
            new[] { "Ray tracing", "^rt_|^bvh" }, new[] { "Shadows", "shadow" }, new[] { "Water", "water" },
            new[] { "People and hair", "hair|fur|people|surface" }, new[] { "Textures", "texture|pom|decal" },
            new[] { "Light, fog and reflections", "light|volumetric|reflection|illumination|ssro|mirror|lens|timecycle" },
            new[] { "World and vehicle detail", "tree|grass|imposter|object|vehicle|cull|tessellation|particle|damage" },
            new[] { "Other", "" },
        };
        internal static int KindOf(string key) { return Array.FindIndex(Kinds, k => Regex.IsMatch(key, k[1])); }

        // (Made when its tab is first opened: forty rows are not built for a player who never looks.)
        void GameSettingsWhenShown(string tab, StackPanel body, string section, Func<GameSetting, bool> only)
        {
            var made = false;
            tabs[tab].Checked += delegate { if (!made) { made = true; GameSettings(body, section, only); } };
        }

        void GameSettings(StackPanel body, string section, Func<GameSetting, bool> only)
        {
            List<GameSetting> all;
            try { all = GameSettingsIn(File.ReadAllLines(GameSettingsFile())); } catch (Exception) { all = new List<GameSetting>(); }
            foreach (var s in all.Where(x => x.Section == section && !OwnRows.Contains(x.Key) && (only == null || only(x))))
            {
                var own = s;
                var c = new ComboBox { Style = (Style)window.FindResource("Pick"), Width = 170 };
                foreach (var v in s.Values) c.Items.Add(v);
                if (!s.Values.Contains(s.Value)) c.Items.Add(s.Value);
                c.SelectedItem = s.Value;
                c.SelectionChanged += delegate
                {
                    var file = GameSettingsFile();
                    try { File.WriteAllText(file, GameSettingPut(File.ReadAllText(file), own.Key, (string)c.SelectedItem), new UTF8Encoding(false)); }
                    catch (Exception e) { var note = Find<TextBlock>("Note"); note.Text = own.Title + " was not saved: " + e.Message; note.Foreground = B("Warn"); }
                };
                Option(body, null, s.Title, s.Text, c);
            }
            if (body.Children.Count == 0) body.Children.Add(Text("Start the game once to see these.", 12, "Dim", false));
        }

        // --- The report -----------------------------------------------------------------------------------------
        // `text` without what names the player or the PC: folders, the account's and the PC's name, addresses.
        internal static string Cleaned(string text, IEnumerable<KeyValuePair<string, string>> names)
        {
            foreach (var kv in names.Where(n => n.Key.Length > 2).OrderByDescending(n => n.Key.Length))
                foreach (var form in new[] { kv.Key, kv.Key.Replace("\\", "\\\\"), kv.Key.Replace('\\', '/') }.Distinct())
                    text = Regex.Replace(text, Regex.Escape(form), kv.Value.Replace("$", "$$"), RegexOptions.IgnoreCase);
            text = Regex.Replace(text, @"([A-Za-z]:[\\/]+Users[\\/]+)[^\\/""\r\n]+", "$1<user>", RegexOptions.IgnoreCase);
            return Regex.Replace(text, @"[A-Za-z0-9._%+-]+@[A-Za-z0-9.-]+\.[A-Za-z]{2,}", "<address>");
        }

        IEnumerable<KeyValuePair<string, string>> PersonalNames()
        {
            yield return new KeyValuePair<string, string>(GameDir(), "<game>");
            yield return new KeyValuePair<string, string>(DataDir(), "<data>");
            yield return new KeyValuePair<string, string>(root, "<victyx>");
            yield return new KeyValuePair<string, string>(savesBox.Text.Trim().TrimEnd('\\'), "<saves>");
            yield return new KeyValuePair<string, string>(Environment.GetFolderPath(Environment.SpecialFolder.UserProfile), "<home>");
            yield return new KeyValuePair<string, string>(Environment.UserName, "<user>");
            yield return new KeyValuePair<string, string>(Environment.MachineName, "<pc>");
        }

        // The last `most` bytes of a file another program may still be writing.
        static string TailOf(string file, long most)
        {
            using (var f = new FileStream(file, FileMode.Open, FileAccess.Read, FileShare.ReadWrite | FileShare.Delete))
            {
                if (f.Length > most) f.Seek(-most, SeekOrigin.End);
                using (var r = new StreamReader(f, Encoding.UTF8)) return r.ReadToEnd();
            }
        }

        void WriteReport(string zip)
        {
            var names = PersonalNames().ToList();
            string exe; List<string> args; SortedDictionary<string, string> env;
            Plan(out exe, out args, out env);
            var parts = new Dictionary<string, string>();
            parts["pc.txt"] = string.Join(Environment.NewLine, new[] {
                "Card: " + pc.Card + " (" + pc.Vram + " GB)", "RAM: " + pc.Ram + " GB", "Processor threads: " + pc.Threads,
                "Display: " + pc.Width + "x" + pc.Height, "Windows: " + Registry.GetValue(@"HKEY_LOCAL_MACHINE\SOFTWARE\Microsoft\Windows NT\CurrentVersion", "CurrentBuildNumber", "?"), "Preset: " + CurrentPreset(),
                "Arguments: " + string.Join(" ", args.Select(Quote)), "" }.Concat(env.Select(kv => kv.Key + "=" + kv.Value)));
            var logs = System.IO.Path.Combine(DataDir(), "logs");
            if (Directory.Exists(logs))
                foreach (var f in new DirectoryInfo(logs).GetFiles().Where(f => f.Extension == ".log" || f.Extension == ".txt" || f.Extension == ".json").OrderByDescending(f => f.LastWriteTimeUtc).Take(4))
                    try { parts["logs/" + f.Name] = TailOf(f.FullName, 16L << 20); } catch (IOException) { }
            // The crash log of each title, beside its settings, and the stall log above them.
            var kept = new DirectoryInfo(System.IO.Path.Combine(DataDir(), "data"));
            if (kept.Exists)
                foreach (var f in kept.GetFiles("stalls.log").Concat(kept.GetDirectories().SelectMany(d => d.GetFiles("crashes.log"))))
                    try { parts["data/" + (f.Directory.FullName == kept.FullName ? "" : f.Directory.Name + "/") + f.Name] = TailOf(f.FullName, 4L << 20); } catch (IOException) { }
            try { parts["settings.ini"] = File.ReadAllText(GameSettingsFile()); } catch (Exception) { }
            // The summary (version, mods, checks), and the last sessions' records.
            try { parts["summary.txt"] = Summary(); } catch (Exception) { }
            foreach (var s in Sessions().Take(5))
                try { parts["sessions/" + System.IO.Path.GetFileName(s.File)] = File.ReadAllText(s.File); } catch (IOException) { }
            if (File.Exists(zip)) File.Delete(zip);
            using (var z = ZipFile.Open(zip, ZipArchiveMode.Create))
                foreach (var part in parts)
                    using (var w = new StreamWriter(z.CreateEntry(part.Key).Open(), new UTF8Encoding(false))) w.Write(Cleaned(part.Value, names));
        }

        void SaveReport()
        {
            var ask = new SaveFileDialog { FileName = "VIctyx-report-" + DateTime.Now.ToString("yyyy-MM-dd", Inv) + ".zip", Filter = "Zip file|*.zip", InitialDirectory = Environment.GetFolderPath(Environment.SpecialFolder.DesktopDirectory) };
            if (ask.ShowDialog(window) != true) return;
            var note = Find<TextBlock>("Note");
            try { WriteReport(ask.FileName); note.Text = "Report saved. Check it before posting."; note.Foreground = B("Faint"); }
            catch (Exception e) { note.Text = "The report was not saved: " + e.Message; note.Foreground = B("Warn"); }
            note.ToolTip = note.Text;
        }

        // One option: its name, a few words under it if they help, and a switch or a control.
        Grid Option(StackPanel stack, string key, string title, string blurb, FrameworkElement control)
        {
            if (stack.Children.Count > 0 && stack.Children[stack.Children.Count - 1] is Grid)
                stack.Children.Add(new Rectangle { Height = 1, Fill = B("Line"), Opacity = 0.6 });
            var g = new Grid { Margin = new Thickness(0, 10, 0, 10), Background = Brushes.Transparent };
            g.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
            g.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
            g.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
            var texts = new StackPanel { Margin = new Thickness(0, 0, 16, 0), VerticalAlignment = VerticalAlignment.Center };
            texts.Children.Add(Text(title, 13.5, "Text", true));
            if (!string.IsNullOrEmpty(blurb)) { var d = Text(blurb, 12, "Dim", false); d.Margin = new Thickness(0, 2, 0, 0); texts.Children.Add(d); }
            g.Children.Add(texts);
            if (control != null) { Grid.SetColumn(control, 1); control.Margin = new Thickness(0, 0, key != null ? 14 : 0, 0); g.Children.Add(control); }
            if (key != null)
            {
                var cb = new CheckBox { Style = (Style)window.FindResource("Switch") };
                Grid.SetColumn(cb, 2);
                g.Children.Add(cb);
                cb.Checked += delegate { Changed(key); };
                cb.Unchecked += delegate { Changed(key); };
                checks[key] = cb;
                rows[key] = g;
            }
            stack.Children.Add(g);
            return g;
        }

        ComboBox Pick(string key, string[] items, double width)
        {
            var c = new ComboBox { Style = (Style)window.FindResource("Pick"), Width = Math.Max(width, 170) };
            foreach (var i in items) c.Items.Add(i);
            c.SelectedIndex = 0;
            c.SelectionChanged += delegate { Changed(key); };
            picks[key] = c;
            return c;
        }

        TextBox Field(double width, double tall)
        {
            var t = new TextBox { Style = (Style)window.FindResource("Field"), Width = width };
            if (tall > 0)
            {
                t.Height = tall; t.AcceptsReturn = true; t.TextWrapping = TextWrapping.NoWrap;
                t.VerticalScrollBarVisibility = ScrollBarVisibility.Auto; t.FontFamily = new FontFamily("Consolas"); t.FontSize = 12;
            }
            else { t.Height = 30; t.VerticalContentAlignment = VerticalAlignment.Center; }
            t.TextChanged += delegate { Changed(); };
            return t;
        }

        StackPanel FolderRow(TextBox box, string prompt)
        {
            var browse = new Button { Style = (Style)window.FindResource("Ghost"), Content = "Browse", Height = 30, Margin = new Thickness(8, 0, 0, 0) };
            browse.Click += delegate
            {
                using (var dlg = new System.Windows.Forms.FolderBrowserDialog())
                {
                    dlg.Description = prompt;
                    if (Directory.Exists(box.Text.Trim())) dlg.SelectedPath = box.Text.Trim();
                    if (dlg.ShowDialog() == System.Windows.Forms.DialogResult.OK) box.Text = dlg.SelectedPath;
                }
            };
            var row = new StackPanel { Orientation = Orientation.Horizontal };
            row.Children.Add(box); row.Children.Add(browse);
            return row;
        }

        static Dictionary<string, int> S(int console, int upscaler, int scale, int fsr, int texture, int streamMb)
        {
            return new Dictionary<string, int> {
                { "Console", console }, { "Resolution", 0 }, { "Upscaler", upscaler }, { "Scale", scale }, { "FsrVersion", fsr },
                { "Fg", 0 }, { "Texture", texture }, { "Rate", 0 }, { "Stream", streamMb }, { "Card", 0 } };
        }

        // --- The window ----------------------------------------------------------------------------------
        void Build()
        {
            using (var s = Assembly.GetExecutingAssembly().GetManifestResourceStream("Window.xaml"))
                window = (Window)XamlReader.Load(s);
            // Every rounded box, the templates' and the drop-down lists' included, becomes a HUD plate.
            Plates.Hook(window);

            // (Picks by index: Console 0 Series X, 1 Series S; Upscaler 0 automatic, 1 off, 2 FSR, 3 DLSS;
            // Scale 0 automatic ... 6 ultra performance; FsrVersion 0 automatic, 1 3.1, 2 4; Texture 0 full,
            // 1 medium, 2 low.)
            presets.Add(new Preset("Best", "Performance", "", "Highest frame rate.", S(0, 0, 5, 1, 0, 0)));
            presets.Add(new Preset("Balanced", "Balanced", "", "Sharper, a few frames slower.", S(0, 0, 4, 0, 0, 0)));
            presets.Add(new Preset("Sharp", "Quality", "", "Sharpest with upscaling.", S(0, 0, 3, 0, 0, 0)));
            presets.Add(new Preset("Native", "Native", "", "No upscaling. Slowest.", S(0, 1, 0, 0, 0, 0)));
            presets.Add(new Preset("Memory", "Low memory", "", "10-12 GB cards or under 24 GB RAM.", S(1, 0, 0, 1, 0, 0)));
            presets.Add(new Preset("Small", "8 GB card", "", "Low memory with lighter textures.", S(1, 0, 0, 1, 1, 3000)));
            presets.Add(new Preset("Custom", "Custom", "", "", new Dictionary<string, int>()));
            foreach (var p in presets)
            {
                var rb = new RadioButton { Style = (Style)window.FindResource("Preset"), GroupName = "preset", Tag = p.Key };
                var inner = new StackPanel();
                var top = new DockPanel();
                // (Shown on the one this PC is recommended, once the PC is read: Recommend.)
                {
                    var chip = new Border { Visibility = Visibility.Collapsed, CornerRadius = new CornerRadius(4), Background = B("Accent"), Padding = new Thickness(8, 1, 8, 2), VerticalAlignment = VerticalAlignment.Center };
                    chip.Child = Text("For this PC", 10.5, "Text", true);
                    chips[p.Key] = chip;
                    DockPanel.SetDock(chip, Dock.Right);
                    top.Children.Add(chip);
                }
                top.Children.Add(Text(p.Title, 14.5, "Text", true));
                inner.Children.Add(top);
                if (p.Text != "") { var t = Text(p.Text, 12, "Dim", false); t.Margin = new Thickness(0, 4, 0, 0); inner.Children.Add(t); }
                rb.Content = inner;
                var key = p.Key;
                rb.Click += delegate { ApplyPreset(key); };
                Find<StackPanel>("Presets").Children.Add(rb);
                presetButtons[p.Key] = rb;
            }
            UserPresetsRow();

            Page("Main");
            var sec = Section("Game");
            gameBox = Field(250, 0);
            Option(sec, null, "Game folder", null, FolderRow(gameBox, "The folder with game_scarlett_master.exe"));

            sec = Section("Performance");
            Option(sec, null, "Upscaler", null, Pick("Upscaler", new[] { "Automatic", "Off", "AMD FSR", "NVIDIA DLSS" }, 150));
            Option(sec, null, "Render size", "Automatic uses the in-game setting (F10).", Pick("Scale", new[] { "Automatic", "Native", "Ultra quality", "Quality", "Balanced", "Performance", "Ultra performance" }, 170));
            Option(sec, null, "Window size", null, Pick("Resolution", WindowSizes, 170));
            Option(sec, null, "Frame-rate cap", null, Pick("Rate", new[] { "60", "40", "30" }, 90));
            Option(sec, "Fg", "Frame generation", "Adds input delay.", null);
            Option(sec, "RaysOff", "Ray tracing off", null, null);
            Option(sec, null, "Console profile", "Series S uses less memory.", Pick("Console", new[] { "Series X (4K)", "Series S (1080p)" }, 170));
            Option(sec, null, "Texture quality", null, Pick("Texture", new[] { "Full", "Medium", "Low" }, 150));

            Page("Display and controls");
            sec = Section("Display");
            Option(sec, "Borderless", "Borderless full screen", "Faster than windowed.", null);
            Option(sec, "Hdr", "HDR", null, null);
            Option(sec, "Overlay", "Performance overlay", "F9 changes its size.", null);
            sec = Section("Controls");
            trueKeysRow = Option(sec, null, "truekeys is installed", "It handles keyboard and mouse. Remove it under Add-ons to use the options below.", null);
            Option(sec, "KBM", "Keyboard and mouse", "Off uses a controller.", null);
            sens = Field(64, 0);
            rows["Sens"] = Option(sec, null, "Mouse sensitivity", "Default: 0", sens);
            Option(sec, "InvertY", "Invert mouse Y", null, null);

            // Measured gains on other hardware than the PC they were found on: ticked on a first start where
            // this PC is of that kind (`OtherHardware`), each also a switch of its own. A line says on what PC
            // a gain was measured, and nothing where it was not.
            Page("Advanced");
            sec = Section("Performance");
            Option(sec, null, "FSR version", "3.1 is faster, 4 is sharper.", Pick("FsrVersion", new[] { "Automatic", "3.1", "4" }, 120));
            Option(sec, "AntiLag", "AMD Anti-Lag 2", "Radeon only. Not with frame generation.", null);
            // (The NVIDIA heap row goes here once the PC is read.)
            heapSlot = new StackPanel();
            sec.Children.Add(heapSlot);
            Option(sec, "FewCores", "6-core CPU fix", "For long freezes on 6 cores or fewer.", null);
            Option(sec, "QuickShaders", "Fewer shader hitches", "For slower CPUs. Objects may pop in late, once.", null);
            Option(sec, "AudioWorker", "Separate audio threads", "For crackling sound on 6 cores or fewer.", null);
            Option(sec, "DetailByRender", "Detail distance follows render size", "Below 1440p, distant detail drops sooner.", null);
            Option(sec, "AsyncCompute", "Async compute", "For Radeon cards.", null);
            Option(sec, "FloatForms", "Faster shader math", "Same picture. Rebuilds all shaders once (slow).", null);
            Option(sec, "LightFx", "Lighter effects", "Drops fog, ambient occlusion, far shadows, skin detail and depth of field.", null);
            Option(sec, "NoRt", "No ray tracing card", "For GTX 16 cards. Slow, untested.", null);

            sec = Section("Memory (0 = automatic)");
            stream = Field(64, 0);
            Option(sec, null, "Streaming budget (MB)", "Lower for 16 GB RAM.", stream);
            card = Field(64, 0);
            Option(sec, null, "Video memory budget (MB)", "Lower for 8 GB cards.", card);

            sec = Section("Extra settings (NAME=value, one per line)");
            more = Field(560, 62); more.HorizontalAlignment = HorizontalAlignment.Left; more.Margin = new Thickness(0, 8, 0, 10);
            sec.Children.Add(more);

            Page("Picture");
            var picture = Section("In-game settings (F10)");
            GameSettingsWhenShown("Picture", picture, "picture", null);

            Page("Graphics");
            var quality = Section("In-game quality settings (F10, untested)");
            for (var k = 0; k < Kinds.Length; k++)
            {
                var kind = k;
                Group(quality, Kinds[k][0], null, s => GameSettings(s, "untested", x => KindOf(x.Key) == kind));
            }

            AddOnsPage();
            ModsPage();
            ModBrowserPage();
            SessionsPage();
            UpdatesPage();

            Page("Files");
            sec = Section(null);
            savesBox = Field(250, 0);
            Option(sec, null, "Import saves from", "Copied once.", FolderRow(savesBox, "The 7952987A folder of an older build"));
            dataBox = Field(250, 0);
            Option(sec, null, "Data folder", "Saves and shader cache.", FolderRow(dataBox, "Where VIctyx keeps saves, settings and its cache"));
            Option(sec, "ShowLog", "Show the log window", null, null);
            Option(sec, "Stay", "Keep the launcher open", null, null);
            Option(sec, "ScaleWindow", "Scale with window size", null, null);
            var report = new Button { Style = (Style)window.FindResource("Ghost"), Content = "Save report", Height = 30 };
            report.Click += delegate { SaveReport(); };
            Option(sec, null, "Report a problem", "Zips logs, settings and PC specs for a bug report. Personal details removed. Nothing is sent.", report);
            StoragePart();


            sens.Text = "0"; stream.Text = "0"; card.Text = "0";
        }

        // (The updates' choices are no part of a preset.)
        void Changed(string key = null)
        {
            if (loading) return;
            // (Not a setting of the picture or the speed: the preset stays.)
            if (key == "NoMods") { Update(); return; }
            if (key == "ScaleWindow" || key == "Stay" || key == "ShowLog") { WindowScale(); return; }
            if (key == "Versions" || key == "AutoUpdate" || key == "CheckUpdates")
            {
                if (key == "Versions") { found = null; updateText = ""; }
                Update();
                if (key == "Versions" && (On("CheckUpdates") || On("AutoUpdate"))) Check(false);
                return;
            }
            presetButtons["Custom"].IsChecked = true;
            Update();
        }

        void ApplyPreset(string key)
        {
            loading = true;
            var set = presets.First(p => p.Key == key).Set;
            foreach (var kv in set)
            {
                if (checks.ContainsKey(kv.Key)) checks[kv.Key].IsChecked = kv.Value != 0;
                else if (picks.ContainsKey(kv.Key)) picks[kv.Key].SelectedIndex = kv.Value;
                else if (kv.Key == "Stream") stream.Text = kv.Value.ToString(Inv);
                else if (kv.Key == "Card") card.Text = kv.Value.ToString(Inv);
            }
            presetButtons[key].IsChecked = true;
            loading = false;
            Update();
        }

        static decimal Number(TextBox box, decimal max, bool whole)
        {
            decimal v;
            if (!decimal.TryParse(box.Text.Trim(), NumberStyles.Float, Inv, out v)) return 0;
            v = Math.Max(0, Math.Min(max, v));
            return whole ? Math.Floor(v) : v;
        }

        void Dim(string key, bool on)
        {
            FrameworkElement r;
            if (rows.TryGetValue(key, out r)) { r.IsEnabled = on; r.Opacity = on ? 1.0 : 0.38; }
        }

        bool On(string key) { return checks[key].IsChecked == true; }

        string GameDir() { return gameBox.Text.Trim().TrimEnd('\\'); }

        string DataDir()
        {
            var d = dataBox.Text.Trim().TrimEnd('\\');
            if (d != "") return d;
            var parent = System.IO.Path.GetDirectoryName(root);
            return System.IO.Path.Combine(string.IsNullOrEmpty(parent) ? root : parent, "VIctyx-data");
        }

        string WindowSize()
        {
            int i = picks["Resolution"].SelectedIndex;
            if (i > 0) return WindowSizes[i];
            int fit = DisplayFit(picks["Console"].SelectedIndex == 1);
            return fit > 0 ? WindowSizes[fit] : "";
        }

        static string FirstDir(params string[] dirs)
        {
            foreach (var d in dirs) if (Directory.Exists(d)) return d;
            return "";
        }

        // AMD's FidelityFX files: bin\fsr in a release, ext\fidelityfx in or beside a source tree.
        string FsrDir()
        {
            var parent = System.IO.Path.GetDirectoryName(root) ?? root;
            return FirstDir(System.IO.Path.Combine(binDir, "fsr"), System.IO.Path.Combine(root, @"ext\fidelityfx"), System.IO.Path.Combine(parent, @"ext\fidelityfx"));
        }

        // What Launch starts: victyx-engine.exe's arguments and the settings it is given.
        void Plan(out string exe, out List<string> args, out SortedDictionary<string, string> env)
        {
            var game = System.IO.Path.Combine(GameDir(), "game_scarlett_master.exe");
            exe = game;
            var data = DataDir();
            env = new SortedDictionary<string, string>(StringComparer.Ordinal);
            env["VICTYX_DATA_DIR"] = System.IO.Path.Combine(data, "data");
            env["VICTYX_CACHE_DIR"] = System.IO.Path.Combine(data, "cache");
            // (What the session was like, written by the game for the status line: SessionRecord.)
            env["VICTYX_SESSION_FILE"] = System.IO.Path.Combine(data, @"logs\session.json");
            var replace = FirstDir(System.IO.Path.Combine(binDir, "shader-replace"), System.IO.Path.Combine(root, @"target\shader-replace"));
            if (replace != "") env["VICTYX_SHADER_REPLACE"] = replace;
            var fsr = FsrDir();
            if (fsr != "") env["VICTYX_FSR_PATH"] = fsr;
            var dlss = DlssDir();
            if (dlss != "") env["VICTYX_DLSS_PATH"] = dlss;
            env["VICTYX_FRAME_RATE"] = new[] { "60", "40", "30" }[picks["Rate"].SelectedIndex];
            env["VICTYX_FRAME_GENERATION"] = On("Fg") ? "2x" : "off";
            var size = WindowSize();
            if (size != "") env["VICTYX_RESOLUTION"] = size;
            var up = new[] { "", "off", "fsr", "dlss" }[picks["Upscaler"].SelectedIndex];
            if (up != "") env["VICTYX_UPSCALER"] = up;
            if (up != "off" && picks["Scale"].SelectedIndex > 0) env["VICTYX_UPSCALER_SCALE"] = ScaleValues[picks["Scale"].SelectedIndex];
            if ((up == "" || up == "fsr") && picks["FsrVersion"].SelectedIndex > 0) env["VICTYX_FSR_VERSION"] = new[] { "", "3", "4" }[picks["FsrVersion"].SelectedIndex];
            if (picks["Texture"].SelectedIndex > 0) env["VICTYX_TEXTURE_DETAIL"] = picks["Texture"].SelectedIndex.ToString(Inv);
            if (TrueKeysIn(GameDir()))
            {
                // truekeys turns keys and mouse into the game's own actions: the engine leaves them alone.
                env["VICTYX_CONTROLS"] = "native";
                env["VICTYX_PROMPTS"] = "xbox";
            }
            else if (On("KBM"))
            {
                env["VICTYX_CONTROLS"] = "mnk";
                var sv = Number(sens, 10, false);
                if (sv > 0) env["VICTYX_MOUSE_SENS"] = sv.ToString("0.##", Inv);
                if (On("InvertY")) env["VICTYX_MOUSE_INVERT_Y"] = "1";
            }
            if (On("Overlay")) env["VICTYX_PERF_OVERLAY"] = "1";
            if (On("NoMods")) env["VICTYX_NO_MODS"] = "1";
            if (On("Hdr")) env["VICTYX_HDR"] = "1";
            if (On("AntiLag") && !On("Fg")) env["VICTYX_ANTILAG2"] = "1";
            if (On("Borderless")) env["VICTYX_DISPLAY_MODE"] = "borderless";
            if (On("FewCores")) { env["VICTYX_WORKERS_IN_PLAY"] = "2"; env["VICTYX_TITLE_HIGHEST"] = "-1"; env["VICTYX_SOUND_THREADS"] = "1"; }
            if (On("QuickShaders")) env["VICTYX_PIPELINE_WAIT_MS"] = "8";
            if (On("DetailByRender")) env["VICTYX_DETAIL_BY_RENDER"] = "1";
            if (On("LightFx")) env["VICTYX_EFFECTS_OFF"] = "fogvol,ao,cloudshadow,farshadow,skin,dof";
            if (On("NoRt")) env["VICTYX_ALLOW_NO_RT"] = "1";
            if (On("RaysOff")) env["VICTYX_RT"] = "off";
            if (On("FloatForms")) env["VICTYX_MINMAX_EQUAL"] = "1";
            if (On("AudioWorker")) env["VICTYX_AUDIO_ASYNC"] = "1";
            if (On("AsyncCompute")) { env["VICTYX_ASYNC_COMPUTE"] = "1"; env["VICTYX_SUBRENDER_WORKERS"] = "5"; env["VICTYX_TITLE_ASYNC_COMPUTE"] = "1"; }
            foreach (var raw in more.Text.Split('\n'))
            {
                var line = raw.Trim();
                if (line == "" || line.StartsWith("#")) continue;
                var m = Regex.Match(line, @"^([A-Za-z_][A-Za-z0-9_]*)\s*=\s*(.*)$");
                if (m.Success) env[m.Groups[1].Value.ToUpperInvariant()] = m.Groups[2].Value;
            }
            args = new List<string> { "run", exe, "--execute", "--console", picks["Console"].SelectedIndex == 1 ? "series-s" : "series-x" };
            var sb = (int)Number(stream, 65536, true);
            if (sb > 0) { args.Add("--stream-budget"); args.Add(sb.ToString(Inv)); }
            var cbud = (int)Number(card, 65536, true);
            if (cbud > 0) { args.Add("--card-budget"); args.Add(cbud.ToString(Inv)); }
        }

        // What a start here should know first: shaders still to be prepared, and drives too full for them (the
        // graphics driver's copy on the system drive, the engine's in the data folder).
        List<string> BeforeStart()
        {
            var say = new List<string>();
            var data = DataDir();
            bool prepared = false;
            try { prepared = Directory.Exists(System.IO.Path.Combine(data, @"cache\pipelines")) && Directory.EnumerateFileSystemEntries(System.IO.Path.Combine(data, @"cache\pipelines")).Any(); } catch (Exception) { }
            if (!prepared) say.Add("First start builds shaders at the title screen. This can take over 15 minutes.");
            long system = FreeGb(Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData)), own = FreeGb(data);
            if (system >= 0 && system < (prepared ? 2 : 10)) say.Add("Only " + system + " GB free on the Windows drive (driver shader cache).");
            if (own >= 0 && own < (prepared ? 5 : 20)) say.Add("Only " + own + " GB free on the data folder's drive.");
            return say;
        }

        // Free space on a path's drive in GB, -1 where it cannot be read.
        static long FreeGb(string path)
        {
            try { return new DriveInfo(System.IO.Path.GetPathRoot(System.IO.Path.GetFullPath(path))).AvailableFreeSpace >> 30; } catch (Exception) { return -1; }
        }

        void Update()
        {
            if (loading) return;
            bool upscaled = picks["Upscaler"].SelectedIndex != 1;
            picks["Scale"].IsEnabled = upscaled;
            picks["FsrVersion"].IsEnabled = picks["Upscaler"].SelectedIndex == 0 || picks["Upscaler"].SelectedIndex == 2;
            var trueKeys = TrueKeysIn(GameDir());
            trueKeysRow.Visibility = trueKeys ? Visibility.Visible : Visibility.Collapsed;
            Dim("KBM", !trueKeys);
            Dim("Sens", On("KBM") && !trueKeys);
            Dim("InvertY", On("KBM") && !trueKeys);
            AddOnsShow();
            UpdatesShow();
            Dim("AntiLag", !On("Fg"));

            problem = "";
            var notes = new List<string>();
            var gameDir = GameDir();
            if (gameDir == "") problem = "Choose the game folder.";
            else if (!File.Exists(System.IO.Path.Combine(gameDir, "game_scarlett_master.exe"))) problem = "No game_scarlett_master.exe in " + gameDir + ".";
            else if (addOns.Any(a => a.Busy)) problem = "Add-on installing...";
            else if (updating.Busy) problem = "Update in progress.";
            if (victyx == "") problem = "victyx-engine.exe is missing from the bin folder.";
            var saves = savesBox.Text.Trim().TrimEnd('\\');
            if (saves != "" && !Directory.Exists(System.IO.Path.Combine(saves, "saves"))) notes.Add("No saves in " + saves + ".");
            notes.AddRange(BeforeStart());
            int up = picks["Upscaler"].SelectedIndex;
            if (up == 2 && FsrDir() == "") notes.Add("AMD FSR not installed (Add-ons).");
            if (up == 3 && DlssDir() == "") notes.Add("NVIDIA DLSS not installed (Add-ons).");
            if (up == 0 && FsrDir() == "" && DlssDir() == "") notes.Add("No upscaler installed (Add-ons).");
            if (On("Fg")) notes.Add("Frame generation on: FPS counts generated frames.");

            var note = Find<TextBlock>("Note");
            if (problem != "") { note.Text = problem; note.Foreground = B("Warn"); }
            else if (notes.Count > 0) { note.Text = string.Join(" ", notes); note.Foreground = B("Warn"); }
            else if (adviceLine != "" && adviceWarn) { note.Text = adviceLine; note.Foreground = B("Warn"); }
            // (What the PC is, then how the last session ran on it.)
            else if (adviceLine != "" || LastSession() != "") { note.Text = (adviceLine + "\n" + LastSession()).Trim(); note.Foreground = B("Faint"); }
            else { note.Text = "First start builds shaders and can take several minutes."; note.Foreground = B("Faint"); }
            note.ToolTip = note.Text;
            Find<Button>("GoButton").IsEnabled = problem == "";
            // (Settings changed: the checks before a start are made again.)
            Find<Button>("GoButton").Content = "Launch"; problemsShown = null;
            Find<Button>("BenchButton").IsEnabled = problem == "";
            Find<Button>("TuneButton").IsEnabled = problem == "";
            Find<Button>("DeepButton").IsEnabled = problem == "";
            var size = WindowSize();
            if (size == "") size = picks["Console"].SelectedIndex == 1 ? "1920x1080" : "3840x2160";
            var named = new Dictionary<string, string> { { "3840x2160", "4K" }, { "2560x1440", "1440p" }, { "1920x1080", "1080p" }, { "1664x936", "936p" }, { "1280x720", "720p" } };
            Find<TextBlock>("Chip").Text = (picks["Console"].SelectedIndex == 1 ? "Series S" : "Series X") + "  ·  " + named[size] + (On("RaysOff") ? "  ·  ray tracing off" : "  ·  ray tracing");
        }

        // --- Saved choices ---------------------------------------------------------------------------------
        string CurrentPreset()
        {
            foreach (var kv in presetButtons) if (kv.Value.IsChecked == true) return kv.Key;
            return "Custom";
        }

        void SaveState()
        {
            var st = new Dictionary<string, object>();
            st["Sens"] = Number(sens, 10, false).ToString(Inv);
            st["Stream"] = (int)Number(stream, 65536, true);
            st["Card"] = (int)Number(card, 65536, true);
            st["More"] = more.Text; st["Game"] = GameDir(); st["Saves"] = savesBox.Text.Trim(); st["Data"] = dataBox.Text.Trim();
            st["Preset"] = CurrentPreset(); st["UpscalerAsked"] = upscalerAsked; st["VersionsAsked"] = versionsAsked;
            st["UserPresets"] = UserPresetsState();
            WindowSizeSave(st);
            foreach (var kv in picks) st[kv.Key] = kv.Value.SelectedIndex;
            foreach (var kv in checks) st[kv.Key] = kv.Value.IsChecked == true;
            var dir = System.IO.Path.GetDirectoryName(stateFile);
            if (!string.IsNullOrEmpty(dir)) Directory.CreateDirectory(dir);
            WritePatiently(stateFile, new JavaScriptSerializer().Serialize(st));
        }

        // Writes `text` beside `file` and then puts it in its place, tried again for about 2 s while another program
        // holds `file` open for a moment (an antivirus, a backup or the search index reading it right after a write):
        // Windows refuses the replacement until it is closed. A write cut short never takes the old file's place.
        // (After Mandy's launcher.)
        internal static void WritePatiently(string file, string text)
        {
            var part = file + ".part";
            File.WriteAllText(part, text, new UTF8Encoding(false));
            for (int tried = 1; ; tried++)
            {
                try
                {
                    if (File.Exists(file)) File.Replace(part, file, null, true); else File.Move(part, file);
                    return;
                }
                catch (Exception e)
                {
                    // ERROR_ACCESS_DENIED, ERROR_SHARING_VIOLATION, ERROR_LOCK_VIOLATION
                    var code = e.HResult & 0xFFFF;
                    var held = e is UnauthorizedAccessException || code == 5 || code == 32 || code == 33;
                    if (!held || tried >= 20) { try { File.Delete(part); } catch (Exception) { } throw; }
                    System.Threading.Thread.Sleep(100);
                }
            }
        }

        string ReadState()
        {
            var file = stateFile;
            if (!File.Exists(file) && !opts.ContainsKey("state"))
            {
                // The PowerShell launcher's choices, if it was used before.
                var older = System.IO.Path.Combine(System.IO.Path.GetDirectoryName(stateFile), "VIctyx-Launcher-2.json");
                if (File.Exists(older)) file = older;
            }
            if (!File.Exists(file)) return "";
            Dictionary<string, object> have;
            try { have = new JavaScriptSerializer().Deserialize<Dictionary<string, object>>(File.ReadAllText(file)); }
            catch { return ""; }
            if (have == null || have.Count == 0) return "";
            foreach (var kv in picks)
            {
                object v;
                if (have.TryGetValue(kv.Key, out v))
                {
                    int i = Convert.ToInt32(v, Inv);
                    if (i >= 0 && i < kv.Value.Items.Count) kv.Value.SelectedIndex = i;
                }
            }
            foreach (var kv in checks) { object v; if (have.TryGetValue(kv.Key, out v) && v is bool) kv.Value.IsChecked = (bool)v; }
            Func<string, string> str = k => { object v; return have.TryGetValue(k, out v) && v != null ? Convert.ToString(v, Inv) : null; };
            if (str("Sens") != null) sens.Text = str("Sens");
            if (str("Stream") != null) stream.Text = str("Stream");
            if (str("Card") != null) card.Text = str("Card");
            if (str("More") != null) more.Text = str("More");
            if (str("Game") != null) gameBox.Text = str("Game");
            if (str("Saves") != null) savesBox.Text = str("Saves");
            if (str("Data") != null) dataBox.Text = str("Data");
            upscalerAsked = str("UpscalerAsked") == "True";
            versionsAsked = str("VersionsAsked") == "True";
            UserPresetsRead(have);
            savedSize = str("WindowSize");
            var preset = str("Preset");
            return preset != null && presetButtons.ContainsKey(preset) ? preset : "Custom";
        }

        // --- Starting the game -----------------------------------------------------------------------------
        static string Quote(string a) { return a.IndexOfAny(new[] { ' ', '\t', '"' }) >= 0 || a == "" ? "\"" + a.Replace("\"", "\\\"") + "\"" : a; }

        // The benchmark's own folders under the data folder: a copy of the saves to play on, and its result.
        // (A lap of the city moves the player and the title saves by itself: never on the player's own saves.)
        static void BenchmarkPlan(string data, SortedDictionary<string, string> env)
        {
            var bench = System.IO.Path.Combine(data, "benchmark");
            env["VICTYX_DATA_DIR"] = System.IO.Path.Combine(bench, "data");
            env["VICTYX_SESSION_FILE"] = System.IO.Path.Combine(bench, "session.json");
            env["VICTYX_BENCHMARK_DIR"] = bench;
            env["VICTYX_TOUR"] = "1";
        }

        // The copy the benchmark plays on, made anew from the data folder `own` each time: what an earlier
        // benchmark left (its autosaves) is not what the next one loads. Only the copy is ever written.
        static void BenchmarkCopy(string own, string copy)
        {
            if (!copy.EndsWith(@"benchmark\data", StringComparison.OrdinalIgnoreCase)) throw new InvalidOperationException("not the benchmark's folder: " + copy);
            if (Directory.Exists(copy)) Directory.Delete(copy, true);
            if (Directory.Exists(own)) CopyDir(own, copy); else Directory.CreateDirectory(copy);
        }

        // A benchmark's result (benchmark.json, written by the game at the lap's end) as the note's lines:
        // the figures, then the bottleneck. "" if it cannot be read.
        internal static string BenchmarkRecord(string json)
        {
            var inv = System.Globalization.CultureInfo.InvariantCulture;
            Func<string, double> number = name =>
            {
                var m = Regex.Match(json, "\"" + name + "\":" + @"\s*(-?\d+(?:\.\d+)?)");
                double v;
                return m.Success && double.TryParse(m.Groups[1].Value, System.Globalization.NumberStyles.Float, inv, out v) ? v : 0;
            };
            double fps = number("fps"), low = number("ms_99"), worst = number("ms_worst");
            if (fps <= 0) return "";
            var line = "Benchmark: " + fps.ToString("0.0", inv) + " FPS average" + (low > 0 ? ", 1% low " + (1000 / low).ToString("0") + " FPS" : "") + ", worst frame " + worst.ToString("0") + " ms";
            var advice = Regex.Match(json, "\"advice\":" + @"\s*""([a-z]+)""");
            switch (advice.Success ? advice.Groups[1].Value : "")
            {
                case "card": line += "\nBottleneck: GPU"; break;
                case "processor": line += "\nBottleneck: CPU"; break;
                case "cap": line += "\nBottleneck: frame cap"; break;
                case "shared": line += "\nBottleneck: GPU and CPU"; break;
            }
            return line;
        }

        // The benchmark's results so far (history.txt beside benchmark.json): a line a lap, the last twenty,
        // each with when it ran, the settings it ran with, the average rate and the 1% low rate.
        internal static void BenchmarkKeep(string file, string json, string with, DateTime when)
        {
            var inv = System.Globalization.CultureInfo.InvariantCulture;
            var fps = Regex.Match(json, "\"fps\":" + @"\s*(\d+(?:\.\d+)?)");
            var low = Regex.Match(json, "\"ms_99\":" + @"\s*(\d+(?:\.\d+)?)");
            double rate, ms;
            if (!fps.Success || !double.TryParse(fps.Groups[1].Value, System.Globalization.NumberStyles.Float, inv, out rate) || rate <= 0) return;
            var lowRate = low.Success && double.TryParse(low.Groups[1].Value, System.Globalization.NumberStyles.Float, inv, out ms) && ms > 0 ? (1000 / ms).ToString("0", inv) : "";
            var lines = File.Exists(file) ? File.ReadAllLines(file).ToList() : new List<string>();
            lines.Add(string.Join("|", when.ToString("yyyy-MM-dd HH:mm", inv), with.Replace("|", "/"), rate.ToString("0.0", inv), lowRate));
            File.WriteAllLines(file, lines.Skip(Math.Max(0, lines.Count - 20)));
        }

        static List<string[]> BenchmarkKept(string[] lines)
        {
            var inv = System.Globalization.CultureInfo.InvariantCulture;
            double rate;
            return lines.Select(l => l.Split('|')).Where(p => p.Length >= 4 && double.TryParse(p[2], System.Globalization.NumberStyles.Float, inv, out rate) && rate > 0).ToList();
        }

        // The newest result against the one before it, as a line for the note: a change of settings is only
        // worth what it measures. "" with fewer than two results.
        internal static string BenchmarkAgainst(string[] lines)
        {
            var inv = System.Globalization.CultureInfo.InvariantCulture;
            var kept = BenchmarkKept(lines);
            if (kept.Count < 2) return "";
            string[] last = kept[kept.Count - 1], before = kept[kept.Count - 2];
            double now = double.Parse(last[2], inv), then = double.Parse(before[2], inv);
            var change = (int)Math.Round((now / then - 1) * 100);
            var said = change == 0 ? "the same rate now" : "now " + (change > 0 ? "+" : "") + change.ToString(inv) + "%";
            return "The lap before (" + before[0].Substring(5) + ", " + before[1] + "): " + before[2] + " fps; " + said + (last[1] == before[1] ? " with the same settings." : " with " + last[1] + ".");
        }

        // The last results, the newest first, for the button's tooltip. "" with none.
        internal static string BenchmarkList(string[] lines)
        {
            var kept = BenchmarkKept(lines);
            kept.Reverse();
            return string.Join(Environment.NewLine, kept.Take(6).Select(p => p[0].Substring(5) + "   " + p[2] + " fps" + (p[3] != "" ? " (1% low " + p[3] + ")" : "") + "   " + p[1]));
        }

        const string BenchTip = "A 4-minute city lap with these settings, on a copy of your saves. Load your game; the lap starts by itself.";

        void BenchmarkTip()
        {
            var list = "";
            try { list = BenchmarkList(File.ReadAllLines(System.IO.Path.Combine(DataDir(), "benchmark", "history.txt"))); } catch (Exception) { }
            Find<Button>("BenchButton").ToolTip = list == "" ? BenchTip : BenchTip + Environment.NewLine + Environment.NewLine + "Earlier laps:" + Environment.NewLine + list;
        }

        bool benchmarking;

        // The tuning laps (`VICTYX_TUNE`): the switches measured, and the option each one is in this window
        // (null: a line under Extra settings). A fourth entry is the line that turns on a switch the engine
        // has off by default (without one the engine's default is on, and only off needs a line).
        static readonly string[][] Tunable = {
            new[] { "VICTYX_SEND_SPLIT", null, "Split heavy submissions" },
            new[] { "VICTYX_HEAP_COALESCE", null, "Gathered small uploads" },
            new[] { "VICTYX_FEED_EARLY", null, "Uploads sent ahead", "VICTYX_FEED_EARLY=256" },
        };

        // The tuning's laps: a warm-up, then four for each switch (victyx-core tune.rs), each about 2.2 minutes
        // at twice the lap's speed.
        internal static int TuneLaps() { return 1 + 4 * Tunable.Length; }
        internal static int TuneMinutes() { return (int)Math.Round(TuneLaps() * 2.2 / 5) * 5; }

        // What `tune.json` says, put into the choices: a switch faster on is turned on, one faster off is
        // turned off, one with no clear difference is left as it was. The lines say each, for the note.
        internal static List<string> TuneVerdicts(string json, Func<string, bool?, bool> apply)
        {
            var said = new List<string>();
            var top = new JavaScriptSerializer().Deserialize<Dictionary<string, object>>(json);
            object list;
            if (top == null || !top.TryGetValue("switches", out list) || !(list is System.Collections.ArrayList)) return said;
            foreach (var o in (System.Collections.ArrayList)list)
            {
                var d = o as Dictionary<string, object>;
                if (d == null || !d.ContainsKey("name")) continue;
                var name = Convert.ToString(d["name"], Inv);
                var row = Tunable.FirstOrDefault(t => t[0] == name);
                if (row == null) continue;
                var says = d.ContainsKey("says") ? Convert.ToInt32(d["says"], Inv) : 0;
                var gain = d.ContainsKey("gain_percent") ? Convert.ToDouble(d["gain_percent"], Inv) : 0;
                bool? to = says > 0 ? true : says < 0 ? (bool?)false : null;
                var changed = to.HasValue && apply(name, to);
                said.Add(row[2] + " " + (gain >= 0 ? "+" : "") + gain.ToString("0.0", Inv) + "%: " + (to == null ? "no clear difference, left as it was" : (to.Value ? "on" : "off") + (changed ? "" : " (as it was)")));
            }
            return said;
        }

        // Sets a tuned switch: the option's tick, or its line under Extra settings. Whether anything changed.
        bool TuneSet(string name, bool? on)
        {
            var row = Tunable.First(t => t[0] == name);
            if (row[1] != null)
            {
                var was = checks[row[1]].IsChecked == true;
                checks[row[1]].IsChecked = on.Value;
                return was != on.Value;
            }
            var lines = more.Text.Split('\n').Select(l => l.TrimEnd('\r')).Where(l => !Regex.IsMatch(l.Trim(), "^" + name + @"\s*=", RegexOptions.IgnoreCase)).ToList();
            // A switch the engine has on by default needs a line only for off; one it has off, only for on.
            if (row.Length > 3) { if (on.Value) lines.Add(row[3]); }
            else if (!on.Value) lines.Add(name + "=0");
            var text = string.Join(Environment.NewLine, lines.Where(l => l.Trim() != ""));
            var changed = text != string.Join(Environment.NewLine, more.Text.Split('\n').Select(l => l.TrimEnd('\r')).Where(l => l.Trim() != ""));
            more.Text = text;
            return changed;
        }

        // --- Deep tune ------------------------------------------------------------------------------------------
        // Settings that can only change when the game starts, measured across restarts: the game is started four
        // times by itself (off, on, on, off), each time flies one lap at twice the speed and ends (VICTYX_TOUR_QUIT),
        // with the menus passed by pressing A as the test runs do (VICTYX_INPUT_SCRIPT). The faster side is kept
        // where both of its laps beat both of the other's and the gain is at least 1.5% (as VICTYX_TUNE judges).
        // A row: the option, its words, what "on" sets.
        static readonly string[][] Restartable = {
            new[] { "AsyncCompute", "Async compute", "VICTYX_ASYNC_COMPUTE=1;VICTYX_SUBRENDER_WORKERS=5;VICTYX_TITLE_ASYNC_COMPUTE=1" },
        };
        const double DeepLeastGain = 1.5;

        // The sessions still to run and the laps measured: (row, on, fps).
        List<Tuple<int, bool>> deepToRun;
        List<Tuple<int, bool, double>> deepDone;

        // The pad steps that take the game from its start to the world: A every 4 s up to 150 s, then every 8 s.
        internal static string DeepInput()
        {
            var lines = new List<string>();
            for (var t = 10; t <= 150; t += 4) lines.Add(t.ToString(Inv) + ".0s press A");
            for (var t = 154; t <= 600; t += 8) lines.Add(t.ToString(Inv) + ".0s press A");
            return string.Join(Environment.NewLine, lines) + Environment.NewLine;
        }

        // The verdict of one row from its laps: +1 on, -1 off, 0 no clear difference; the gain in percent.
        internal static int DeepVerdict(IList<double> off, IList<double> on, out double gain)
        {
            gain = 0;
            if (off.Count == 0 || on.Count == 0) return 0;
            double a = off.Average(), b = on.Average();
            gain = a > 0 ? (b - a) / a * 100 : 0;
            if (gain >= DeepLeastGain && on.Min() > off.Max()) return 1;
            if (gain <= -DeepLeastGain && on.Max() < off.Min()) return -1;
            return 0;
        }

        void DeepStart()
        {
            if (TrueKeysIn(GameDir()))
            {
                // (truekeys drops a controller's input, the script's too: the game would wait at its title screen.)
                var note = Find<TextBlock>("Note");
                note.Text = "Deep tune needs truekeys removed (Add-ons).";
                note.Foreground = B("Warn"); note.ToolTip = note.Text;
                return;
            }
            deepToRun = new List<Tuple<int, bool>>();
            deepDone = new List<Tuple<int, bool, double>>();
            for (var i = 0; i < Restartable.Length; i++)
                foreach (var on in new[] { false, true, true, false }) deepToRun.Add(Tuple.Create(i, on));
            DeepNext();
        }

        void DeepNext()
        {
            if (deepToRun == null || deepToRun.Count == 0) { DeepFinish(); return; }
            var side = deepToRun[0];
            deepToRun.RemoveAt(0);
            var extra = new Dictionary<string, string>();
            if (side.Item2)
                foreach (var kv in Restartable[side.Item1][2].Split(';').Select(p => p.Split('=')))
                    extra[kv[0]] = kv[1];
            Launch(true, false, extra, side);
        }

        void DeepFinish()
        {
            var note = Find<TextBlock>("Note");
            var said = new List<string>();
            for (var i = 0; i < Restartable.Length; i++)
            {
                var off = deepDone.Where(d => d.Item1 == i && !d.Item2).Select(d => d.Item3).ToList();
                var on = deepDone.Where(d => d.Item1 == i && d.Item2).Select(d => d.Item3).ToList();
                double gain;
                var says = DeepVerdict(off, on, out gain);
                var row = Restartable[i];
                if (off.Count < 2 || on.Count < 2) { said.Add(row[1] + ": not every lap ended, left as it was"); continue; }
                if (says != 0) checks[row[0]].IsChecked = says > 0;
                said.Add(row[1] + " " + (gain >= 0 ? "+" : "") + gain.ToString("0.0", Inv) + "%: " + (says == 0 ? "no clear difference, left as it was" : says > 0 ? "on" : "off"));
            }
            deepToRun = null; deepDone = null;
            SaveState(); Update();
            note.Text = "Deep tune for this PC: " + string.Join("; ", said) + ".";
            note.Foreground = B("Faint"); note.ToolTip = note.Text;
            window.Show(); window.Activate();
        }

        void Launch(bool benchmark = false, bool tune = false, Dictionary<string, string> extra = null, Tuple<int, bool> deepSide = null)
        {
            var note = Find<TextBlock>("Note");
            if (Process.GetProcessesByName("victyx-engine").Length > 0) { note.Text = "The game is already running."; note.Foreground = B("Warn"); return; }
            string exe; List<string> args; SortedDictionary<string, string> env;
            Plan(out exe, out args, out env);
            SaveState();
            var data = DataDir();
            benchmarking = benchmark;
            // (What the lap runs with, for its line in the history.)
            var with = CurrentPreset() + ", " + (env.ContainsKey("VICTYX_RESOLUTION") ? env["VICTYX_RESOLUTION"] : "automatic size");
            if (benchmark)
            {
                var own = env["VICTYX_DATA_DIR"];
                BenchmarkPlan(data, env);
                if (tune)
                {
                    env["VICTYX_TUNE"] = string.Join(",", Tunable.Select(t => t[0]));
                    // (Twice the lap's speed: about 2.2 minutes a lap, TuneLaps().)
                    env["VICTYX_TOUR_SPEED"] = "40";
                    var oldTune = System.IO.Path.Combine(env["VICTYX_BENCHMARK_DIR"], "tune.json");
                    if (File.Exists(oldTune)) File.Delete(oldTune);
                }
                if (deepSide != null)
                {
                    // Nobody plays: the menus are passed by the pad script, one lap at twice the speed, then the end.
                    foreach (var kv in extra) env[kv.Key] = kv.Value;
                    env["VICTYX_TOUR_SPEED"] = "40";
                    env["VICTYX_TOUR_LAPS"] = "1";
                    env["VICTYX_TOUR_QUIT"] = "1";
                    var script = System.IO.Path.Combine(env["VICTYX_BENCHMARK_DIR"], "deep-input.txt");
                    Directory.CreateDirectory(env["VICTYX_BENCHMARK_DIR"]);
                    File.WriteAllText(script, DeepInput());
                    env["VICTYX_INPUT_SCRIPT"] = script;
                    // (A pad plays it, whatever the player uses.)
                    env["VICTYX_CONTROLS"] = "pad";
                }
                try
                {
                    BenchmarkCopy(own, env["VICTYX_DATA_DIR"]);
                    var old = System.IO.Path.Combine(env["VICTYX_BENCHMARK_DIR"], "benchmark.json");
                    if (File.Exists(old)) File.Delete(old);
                }
                catch (Exception e) { note.Text = "The benchmark's copy of the saves could not be made: " + e.Message; note.Foreground = B("Warn"); return; }
            }
            Directory.CreateDirectory(env["VICTYX_DATA_DIR"]);
            Directory.CreateDirectory(System.IO.Path.GetDirectoryName(env["VICTYX_SESSION_FILE"]));
            Directory.CreateDirectory(env["VICTYX_CACHE_DIR"]);
            // Saves of an earlier build, copied once: never over saves already here, and the source is only read.
            var saves = savesBox.Text.Trim().TrimEnd('\\');
            var title = System.IO.Path.Combine(env["VICTYX_DATA_DIR"], "7952987A");
            if (!benchmark && saves != "" && Directory.Exists(System.IO.Path.Combine(saves, "saves")) && !Directory.Exists(System.IO.Path.Combine(title, "saves")))
                foreach (var part in new[] { "saves", "storage" })
                    if (Directory.Exists(System.IO.Path.Combine(saves, part))) CopyDir(System.IO.Path.Combine(saves, part), System.IO.Path.Combine(title, part));

            var line = string.Join(" ", args.Select(Quote));
            var psi = new ProcessStartInfo { UseShellExecute = false, WorkingDirectory = binDir, FileName = victyx, Arguments = line };
            logFile = "";
            if (!On("ShowLog"))
            {
                Directory.CreateDirectory(System.IO.Path.Combine(data, "logs"));
                // The engine writes it itself, so it goes on if this window is closed.
                logFile = System.IO.Path.Combine(data, @"logs\last-run.log");
                psi.CreateNoWindow = true;
            }
            foreach (var k in psi.EnvironmentVariables.Keys.Cast<string>().Where(k => k.StartsWith("VICTYX_", StringComparison.OrdinalIgnoreCase)).ToList())
                psi.EnvironmentVariables.Remove(k);
            foreach (var kv in env) psi.EnvironmentVariables[kv.Key] = kv.Value;
            if (logFile != "") psi.EnvironmentVariables["VICTYX_LOG_FILE"] = logFile;
            MarkStart(with);
            started = Process.Start(psi);
            startedAt = DateTime.Now;
            note.Text = deepSide != null ? "Deep tune: start " + (deepDone.Count + 1) + " of " + (deepDone.Count + deepToRun.Count + 1) + ". Plays by itself: don't touch the controls." : tune ? "Tune: load your game. " + TuneLaps() + " laps run by themselves (about " + TuneMinutes() + " minutes). Close the game after the last." : benchmark ? "Benchmark: load your game. The lap starts by itself." : "Starting…";
            note.Foreground = B("Faint");
            if (!On("Stay")) window.Hide();
            // Watch the first half minute: a start that fails comes back here with the reason. (A benchmark is
            // watched to its end: its result is shown here.)
            watch = new DispatcherTimer { Interval = TimeSpan.FromSeconds(1) };
            watch.Tick += delegate
            {
                if (started.HasExited && benchmark && started.ExitCode == 0 && (DateTime.Now - startedAt).TotalSeconds >= 20)
                {
                    watch.Stop();
                    var result = "";
                    try
                    {
                        var json = File.ReadAllText(System.IO.Path.Combine(env["VICTYX_BENCHMARK_DIR"], "benchmark.json"));
                        result = BenchmarkRecord(json);
                        if (result != "" && deepSide == null)
                        {
                            var history = System.IO.Path.Combine(env["VICTYX_BENCHMARK_DIR"], "history.txt");
                            BenchmarkKeep(history, json, with, DateTime.Now);
                            var against = BenchmarkAgainst(File.ReadAllLines(history));
                            if (against != "") result += Environment.NewLine + against;
                            BenchmarkTip();
                        }
                    }
                    catch (Exception) { }
                    if (deepSide != null)
                    {
                        // This start's lap, then the next start (the window stays hidden until the last).
                        double fps = 0;
                        try
                        {
                            var m = Regex.Match(File.ReadAllText(System.IO.Path.Combine(env["VICTYX_BENCHMARK_DIR"], "benchmark.json")), "\"fps\":" + @"\s*(\d+(?:\.\d+)?)");
                            if (m.Success) fps = double.Parse(m.Groups[1].Value, Inv);
                        }
                        catch (Exception) { }
                        if (fps > 0) deepDone.Add(Tuple.Create(deepSide.Item1, deepSide.Item2, fps));
                        DeepNext();
                        return;
                    }
                    if (tune)
                    {
                        try
                        {
                            var said = TuneVerdicts(File.ReadAllText(System.IO.Path.Combine(env["VICTYX_BENCHMARK_DIR"], "tune.json")), TuneSet);
                            if (said.Count > 0) { result = "Tuned for this PC: " + string.Join("; ", said) + "."; SaveState(); Update(); }
                        }
                        catch (Exception) { result = ""; }
                        if (result == "") result = "Tuning stopped early. Nothing changed.";
                    }
                    note.Text = result != "" ? result : "Benchmark stopped early. No result.";
                    note.Foreground = B(result != "" ? "Faint" : "Warn"); note.ToolTip = note.Text;
                    window.Show(); window.Activate();
                }
                else if (started.HasExited)
                {
                    watch.Stop();
                    if (started.ExitCode != 0 || (DateTime.Now - startedAt).TotalSeconds < 20)
                    {
                        note.Text = "The game stopped: " + LastLine() + " (Sessions: Save report)"; note.Foreground = B("Warn"); note.ToolTip = note.Text;
                        window.Show(); window.Activate();
                    }
                    else if (!On("Stay")) window.Close();
                }
                else if (!benchmark && (DateTime.Now - startedAt).TotalSeconds > 30)
                {
                    watch.Stop();
                    if (!On("Stay")) window.Close(); else { note.Text = "Running."; }
                }
            };
            watch.Start();
        }

        // --- The last session ------------------------------------------------------------------------------
        // What the last play session's log says of its frame rate: the typical rate (the median of the
        // rates the game logged), the slowest tenth, and how long it ran. Read once; "" where there is none.
        string lastSession;
        string lastSessionOf;
        string LastSession()
        {
            // (--session <file>: a record to show, for checking the line and the picture.)
            if (opts.ContainsKey("session")) return SessionRecord(File.ReadAllText(opts["session"]));
            var file = System.IO.Path.Combine(DataDir(), @"logs\last-run.log");
            if (lastSession != null && lastSessionOf == file) return lastSession;
            lastSessionOf = file;
            // The game's own record where it is the newer of the two (it also says what held the rate).
            var record = System.IO.Path.Combine(DataDir(), @"logs\session.json");
            lastSession = "";
            try
            {
                if (File.Exists(record) && (!File.Exists(file) || File.GetLastWriteTimeUtc(record) >= File.GetLastWriteTimeUtc(file).AddMinutes(-2)))
                    lastSession = SessionRecord(File.ReadAllText(record));
            }
            catch (Exception) { }
            if (lastSession == "") lastSession = SessionSummary(file);
            return lastSession;
        }

        static string Ran(double minutes)
        {
            return minutes >= 90 ? (minutes / 60).ToString("0.0", System.Globalization.CultureInfo.InvariantCulture) + " h" : Math.Max(1, Math.Round(minutes)).ToString("0") + " min";
        }

        // The game's record of a session (VICTYX_SESSION_FILE, a small JSON file): the line of the log's summary, and
        // under it the bottleneck for most of the play. "" if it holds
        // under ten seconds of play or cannot be read.
        internal static string SessionRecord(string json)
        {
            var inv = System.Globalization.CultureInfo.InvariantCulture;
            Func<string, double> number = name =>
            {
                var m = Regex.Match(json, "\"" + name + "\":" + @"\s*(-?\d+(?:\.\d+)?)");
                double v;
                return m.Success && double.TryParse(m.Groups[1].Value, System.Globalization.NumberStyles.Float, inv, out v) ? v : 0;
            };
            double seconds = number("seconds"), typical = number("typical_fps"), low = number("slowest_tenth_fps");
            if (seconds < 10 || typical <= 0) return "";
            var line = "Last session (" + Ran(seconds / 60) + "): " + typical.ToString("0") + " FPS median, " + low.ToString("0") + " FPS 10% low";
            double card = number("card"), cap = number("cap"), processor = number("processor");
            var known = card + cap + processor;
            if (known < seconds / 2) return line;
            Func<double, string> share = s => " (" + Math.Round(100 * s / known).ToString("0") + "% of the time)";
            if (card >= 0.6 * known) line += "\nBottleneck: GPU" + share(card);
            else if (processor >= 0.6 * known) line += "\nBottleneck: CPU" + share(processor);
            else if (cap >= 0.6 * known) line += "\nBottleneck: frame cap" + share(cap);
            return line;
        }

        internal static string SessionSummary(string file)
        {
            try
            {
                if (!File.Exists(file)) return "";
                var rates = new List<double>();
                DateTime first = DateTime.MinValue, last = DateTime.MinValue;
                var rate = new Regex(@"^(\S+Z)\s.*?\s(\d+(?:\.\d+)?) fps, ");
                using (var fs = new FileStream(file, FileMode.Open, FileAccess.Read, FileShare.ReadWrite))
                using (var r = new StreamReader(fs))
                {
                    string l;
                    while ((l = r.ReadLine()) != null)
                    {
                        if (l.IndexOf(" fps, ", StringComparison.Ordinal) < 0) continue;
                        var m = rate.Match(Regex.Replace(l, @"\x1b\[[0-9;]*m", ""));
                        if (!m.Success) continue;
                        double fps; DateTime at;
                        if (!double.TryParse(m.Groups[2].Value, System.Globalization.NumberStyles.Float, System.Globalization.CultureInfo.InvariantCulture, out fps)) continue;
                        if (DateTime.TryParse(m.Groups[1].Value, System.Globalization.CultureInfo.InvariantCulture, System.Globalization.DateTimeStyles.AdjustToUniversal, out at))
                        {
                            if (first == DateTime.MinValue) first = at;
                            last = at;
                        }
                        // (Menus and loading screens run at a few frames a second or at the cap: not play.)
                        if (fps >= 5) rates.Add(fps);
                    }
                }
                if (rates.Count < 10) return "";
                rates.Sort();
                double typical = rates[rates.Count / 2], low = rates[rates.Count / 10];
                var ran = Ran((last - first).TotalMinutes);
                return "Last session (" + ran + "): " + typical.ToString("0") + " FPS median, " + low.ToString("0") + " FPS 10% low";
            }
            catch (Exception) { return ""; }
        }

        string LastLine()
        {
            try
            {
                if (logFile == "" || !File.Exists(logFile)) return "no log (Show the log window was on).";
                string last = "no output.";
                using (var fs = new FileStream(logFile, FileMode.Open, FileAccess.Read, FileShare.ReadWrite))
                using (var r = new StreamReader(fs))
                {
                    string l;
                    while ((l = r.ReadLine()) != null)
                    {
                        l = Regex.Replace(l, @"\x1b\[[0-9;]*m", "").Trim();
                        if (l != "") last = l;
                    }
                }
                return last.Length > 300 ? last.Substring(0, 300) + "…" : last;
            }
            catch (Exception e) { return e.Message; }
        }

        static void CopyDir(string from, string to)
        {
            Directory.CreateDirectory(to);
            foreach (var f in Directory.GetFiles(from)) File.Copy(f, System.IO.Path.Combine(to, System.IO.Path.GetFileName(f)), false);
            foreach (var d in Directory.GetDirectories(from)) CopyDir(d, System.IO.Path.Combine(to, System.IO.Path.GetFileName(d)));
        }

        // --- Mark and pictures -------------------------------------------------------------------------------
        BitmapSource Mark(int n)
        {
            double k = n / 64.0;
            var v = new DrawingVisual();
            using (var dc = v.RenderOpen())
            {
                // The icon: a dark plate, VI leaning in the gradient.
                double c = 16 * k, t = Math.Max(1.0, 3 * k);
                var plate = new StreamGeometry();
                using (var x = plate.Open())
                {
                    x.BeginFigure(new Point(c, 0), true, true);
                    x.PolyLineTo(new[] { new Point(n, 0), new Point(n, n - c), new Point(n - c, n), new Point(0, n), new Point(0, c) }, true, false);
                }
                dc.DrawGeometry(B("Card"), null, plate);
                var vi = new FormattedText("VI", CultureInfo.InvariantCulture, FlowDirection.LeftToRight,
                    new Typeface(new FontFamily("Bahnschrift"), FontStyles.Normal, FontWeights.Bold, FontStretches.Condensed), 46 * k, Brushes.White, 1.0);
                var shape = vi.BuildGeometry(new Point(0, 0));
                var at = shape.Bounds;
                var g = new TransformGroup();
                g.Children.Add(new TranslateTransform(-at.X - at.Width / 2, -at.Y - at.Height / 2));
                g.Children.Add(new SkewTransform(-12, 0));
                g.Children.Add(new TranslateTransform(n / 2.0, n / 2.0));
                shape.Transform = g;
                dc.DrawGeometry(B("Accent"), null, shape);
            }
            var bmp = new RenderTargetBitmap(n, n, 96, 96, PixelFormats.Pbgra32);
            bmp.Render(v);
            return bmp;
        }

        // An .ico of the mark (PNG frames), for build.ps1 to put into the exe.
        void SaveIcon(string file)
        {
            var sizes = new[] { 16, 24, 32, 48, 64, 256 };
            var pngs = new List<byte[]>();
            foreach (var n in sizes)
            {
                var enc = new PngBitmapEncoder();
                enc.Frames.Add(BitmapFrame.Create(Mark(n)));
                using (var ms = new MemoryStream()) { enc.Save(ms); pngs.Add(ms.ToArray()); }
            }
            using (var w = new BinaryWriter(File.Create(file)))
            {
                w.Write((short)0); w.Write((short)1); w.Write((short)sizes.Length);
                int offset = 6 + 16 * sizes.Length;
                for (int i = 0; i < sizes.Length; i++)
                {
                    w.Write((byte)(sizes[i] >= 256 ? 0 : sizes[i])); w.Write((byte)(sizes[i] >= 256 ? 0 : sizes[i]));
                    w.Write((byte)0); w.Write((byte)0); w.Write((short)1); w.Write((short)32);
                    w.Write(pngs[i].Length); w.Write(offset);
                    offset += pngs[i].Length;
                }
                foreach (var p in pngs) w.Write(p);
            }
        }

        internal static void SavePng(FrameworkElement e, string file)
        {
            double w = e.ActualWidth, h = e.ActualHeight;
            var v = new DrawingVisual();
            using (var dc = v.RenderOpen()) dc.DrawRectangle(new VisualBrush(e), null, new Rect(0, 0, w, h));
            var bmp = new RenderTargetBitmap((int)Math.Ceiling(w), (int)Math.Ceiling(h), 96, 96, PixelFormats.Pbgra32);
            bmp.Render(v);
            var enc = new PngBitmapEncoder();
            enc.Frames.Add(BitmapFrame.Create(bmp));
            using (var fs = File.Create(file)) enc.Save(fs);
        }

        public int Run(Application app)
        {
            Build();
            if (opts.ContainsKey("icon")) { SaveIcon(opts["icon"]); return 0; }
            // (--benchcopy <data folder>: makes the benchmark's copy of that folder's saves as the button would,
            // for checking it away from the player's own data.)
            if (opts.ContainsKey("benchcopy"))
            {
                var plan = new SortedDictionary<string, string>(StringComparer.Ordinal);
                BenchmarkPlan(opts["benchcopy"], plan);
                BenchmarkCopy(System.IO.Path.Combine(opts["benchcopy"], "data"), plan["VICTYX_DATA_DIR"]);
                return 0;
            }
            pc = ReadPc();
            HeapRow(heapSlot);
            Advise();
            PresetFit();
            chips[advicePreset].Visibility = Visibility.Visible;
            var start = "";
            try { start = ReadState(); } catch { start = ""; }
            // (The last session's record kept, before anything reads the sessions.)
            if (start != "") SessionsKeep();
            if (start != "") { presetButtons[start].IsChecked = true; loading = false; Update(); }
            else
            {
                loading = false;
                ApplyPreset(advicePreset);
                // (A window as large as the screen does not fit in it with its frame: every picture is scaled again.)
                checks["Borderless"].IsChecked = true; presetButtons[advicePreset].IsChecked = true; Update();
                // (A first start: the PC's own help ticked, as the note says.)
                if (SmallCpu()) { checks["FewCores"].IsChecked = true; presetButtons[advicePreset].IsChecked = true; Update(); }
                OtherHardware();
            }

            // (--open "<group>;<group>": those groups open, for a picture. --report <zip>: the report, made there.)
            // (--tab "<name>;<name>": the first from the start, each other one turned to once the window is up.)
            var turn = opts.ContainsKey("tab") ? opts["tab"].Split(';').Where(tabs.ContainsKey).ToList() : new List<string>();
            if (turn.Count > 0) tabs[turn[0]].IsChecked = true;
            if (opts.ContainsKey("open")) foreach (var g in opts["open"].Split(';')) if (groups.ContainsKey(g)) groups[g]();
            // (--put "<key>=<value>": a row of the F10 groups set, as a pick would.)
            if (opts.ContainsKey("put")) { var kv = opts["put"].Split('='); File.WriteAllText(GameSettingsFile(), GameSettingPut(File.ReadAllText(GameSettingsFile()), kv[0], kv[1]), new UTF8Encoding(false)); return 0; }
            if (opts.ContainsKey("newer"))
            {
                var all = Releases(ReadReleases());
                var tag = own != null ? own.Tag : "";
                File.WriteAllLines(opts["newer"], new[] { false, true }.Select(p => (p ? "experimental: " : "stable: ") + (Newer(all, tag, p) ?? new OnPage { Name = "none" }).Name));
                return 0;
            }
            if (opts.ContainsKey("report")) { WriteReport(opts["report"]); return 0; }
            if (opts.ContainsKey("mod-check")) return ModCheck(opts["mod-check"], opts["said"]);
            if (opts.ContainsKey("checkpoint")) { File.WriteAllText(opts["checkpoint"], Checkpoint("by-hand") ?? "none"); return 0; }
            if (opts.ContainsKey("put-back"))
            {
                PutBack(opts["put-back"], false);
                if (opts.ContainsKey("said")) File.WriteAllText(opts["said"], Find<TextBlock>("Note").Text);
                return 0;
            }
            if (opts.ContainsKey("install") || opts.ContainsKey("remove"))
            {
                var remove = opts.ContainsKey("remove");
                var a = addOns.First(x => x.Key == opts[remove ? "remove" : "install"]);
                var said = AddOnDo(a, remove, GameDir(), share => { });
                if (opts.ContainsKey("said")) File.WriteAllText(opts["said"], (said == "" ? "done" : said) + ", installed: " + Installed(a));
                return said == "" ? 0 : 1;
            }
            if (opts.ContainsKey("print"))
            {
                string exe; List<string> args; SortedDictionary<string, string> env;
                Plan(out exe, out args, out env);
                var lines = new List<string> { "preset: " + CurrentPreset(), "problem: " + problem, "known: " + string.Join(" | ", KnownProblems()), "mods: " + string.Join(", ", ModsOn().Select(m => m.Name)), "note: " + Find<TextBlock>("Note").Text, "session: " + (opts.ContainsKey("session") ? SessionRecord(File.ReadAllText(opts["session"])) : LastSession()), "chip: " + Find<TextBlock>("Chip").Text, "pc: " + pc.Ram + " GB, " + pc.Vram + " GB, " + pc.Card + ", " + pc.Threads + " threads", "ticked: " + string.Join(" ", checks.Where(kv => kv.Value.IsChecked == true).Select(kv => kv.Key)), "args: " + string.Join(" ", args.Select(Quote)) };
                lines.AddRange(env.Select(kv => kv.Key + "=" + kv.Value));
                // (--benchmark <file>: a result to read, and what a benchmark would be started with.)
                if (opts.ContainsKey("benchmark"))
                {
                    lines.Add("benchmark: " + BenchmarkRecord(File.ReadAllText(opts["benchmark"])));
                    // (--history <file>: the result is kept there as a lap's would be, and compared.)
                    if (opts.ContainsKey("history"))
                    {
                        BenchmarkKeep(opts["history"], File.ReadAllText(opts["benchmark"]), CurrentPreset() + ", " + (env.ContainsKey("VICTYX_RESOLUTION") ? env["VICTYX_RESOLUTION"] : "automatic size"), DateTime.Now);
                        lines.Add("against: " + BenchmarkAgainst(File.ReadAllLines(opts["history"])));
                        lines.Add("earlier: " + BenchmarkList(File.ReadAllLines(opts["history"])).Replace(Environment.NewLine, " / "));
                    }
                    BenchmarkPlan(DataDir(), env);
                    lines.AddRange(env.Where(kv => kv.Key == "VICTYX_DATA_DIR" || kv.Key == "VICTYX_TOUR" || kv.Key == "VICTYX_BENCHMARK_DIR" || kv.Key == "VICTYX_SESSION_FILE").Select(kv => "benchmark " + kv.Key + "=" + kv.Value));
                }
                // (--tune <file>: what a tune.json would change, applied before the lines below are read.)
                if (opts.ContainsKey("tune"))
                {
                    lines.Add("tune: " + string.Join("; ", TuneVerdicts(File.ReadAllText(opts["tune"]), TuneSet)));
                    Plan(out exe, out args, out env);
                    lines.Add("tuned ticked: " + string.Join(" ", checks.Where(kv => kv.Value.IsChecked == true).Select(kv => kv.Key)));
                    lines.AddRange(env.Where(kv => kv.Key == "VICTYX_SEND_SPLIT" || kv.Key == "VICTYX_HEAP_COALESCE").Select(kv => "tuned " + kv.Key + "=" + kv.Value));
                }
                // (--deep "off,off;on,on": the verdict deep tune would give those laps; and its pad script's length.)
                if (opts.ContainsKey("deep"))
                {
                    var sides = opts["deep"].Split(';').Select(x => x.Split(',').Select(v => double.Parse(v, Inv)).ToList()).ToList();
                    double gain;
                    var says = DeepVerdict(sides[0], sides[1], out gain);
                    lines.Add("deep: " + says + " " + gain.ToString("0.0", Inv) + "%");
                    var pad = DeepInput().Split(new[] { Environment.NewLine }, StringSplitOptions.RemoveEmptyEntries);
                    lines.Add("deep input: " + pad.Length + " steps, " + pad.First() + " .. " + pad.Last());
                }
                File.WriteAllLines(opts["print"], lines);
                return 0;
            }
            if (opts.ContainsKey("picture"))
            {
                window.WindowStartupLocation = WindowStartupLocation.Manual; window.Left = -5000; window.Top = -5000;
                window.ShowInTaskbar = false; window.ShowActivated = false;
                if (opts.ContainsKey("height")) window.Height = double.Parse(opts["height"], Inv);
                if (opts.ContainsKey("width")) window.Width = double.Parse(opts["width"], Inv);
                if (opts.ContainsKey("scale")) { checks["ScaleWindow"].IsChecked = opts["scale"] == "1"; }
                WindowScale();
                window.Show();
                foreach (var name in turn.Skip(1))
                {
                    window.Dispatcher.Invoke(new Action(() => { }), DispatcherPriority.ApplicationIdle);
                    tabs[name].IsChecked = true;
                }
                if (opts.ContainsKey("scroll")) Find<ScrollViewer>("OptionsScroll").ScrollToVerticalOffset(double.Parse(opts["scroll"], Inv));
                window.Dispatcher.Invoke(new Action(() => { }), DispatcherPriority.ApplicationIdle);
                SavePng((FrameworkElement)window.Content, opts["picture"]);
                window.Close();
                return 0;
            }

            try { window.Icon = Mark(64); } catch { }
            WindowSizeBegin();
            Find<Grid>("Header").MouseLeftButtonDown += delegate { try { window.DragMove(); } catch { } };
            Find<Button>("MinButton").Click += delegate { window.WindowState = WindowState.Minimized; };
            Find<Button>("CloseButton").Click += delegate { window.Close(); };
            Find<Button>("FolderButton").Click += delegate
            {
                var d = DataDir();
                Directory.CreateDirectory(d);
                Process.Start(new ProcessStartInfo { FileName = d, UseShellExecute = true });
            };
            Find<Button>("GoButton").Click += delegate { LaunchPressed(); };
            Find<Button>("BenchButton").Click += delegate { Launch(true); };
            Find<Button>("TuneButton").Click += delegate { Launch(true, true); };
            Find<Button>("DeepButton").Click += delegate { DeepStart(); };
            BenchmarkTip();
            window.Closing += delegate { try { if (started == null) SaveState(); } catch { } };
            window.ContentRendered += delegate { UpdatesBegin(); };
            if (opts.ContainsKey("go")) window.ContentRendered += delegate { if (problem == "") Launch(); };
            return app.Run(window);
        }
    }

    // A HUD plate in place of a rounded box: the box's top-left and bottom-right corners cut at
    // 45 degrees by the radius it had (each only where that corner was round), as the game's
    // panels and settings menu. The clip cuts the box; an adorner draws its outline along the cuts.
    static class Plates
    {
        static readonly HashSet<object> seen = new HashSet<object>();

        // (After each layout: a template applied since, or a row added, has boxes of its own.)
        public static void Hook(Window w)
        {
            w.LayoutUpdated += delegate { Walk(w); };
        }

        static void Walk(DependencyObject d)
        {
            var b = d as Border;
            if (b != null) Apply(b);
            var cb = d as ComboBox;
            if (cb != null && seen.Add(cb))
                cb.DropDownOpened += delegate {
                    cb.Dispatcher.BeginInvoke(new Action(() => {
                        var pop = cb.Template.FindName("PART_Popup", cb) as System.Windows.Controls.Primitives.Popup;
                        if (pop != null && pop.Child != null) Walk(pop.Child);
                    }), DispatcherPriority.Loaded);
                };
            int n = VisualTreeHelper.GetChildrenCount(d);
            for (int i = 0; i < n; i++) Walk(VisualTreeHelper.GetChild(d, i));
        }

        static void Apply(Border b)
        {
            var r = b.CornerRadius;
            if (Math.Max(r.TopLeft, r.BottomRight) < 4 || !seen.Add(b)) return;
            double tl = r.TopLeft > 0 ? r.TopLeft : 0, br = r.BottomRight > 0 ? r.BottomRight : 0;
            b.CornerRadius = new CornerRadius(0);
            Action shape = delegate {
                double w = b.ActualWidth, h = b.ActualHeight;
                double a = Math.Min(tl, Math.Min(w, h) / 2), c = Math.Min(br, Math.Min(w, h) / 2);
                var g = new StreamGeometry();
                using (var x = g.Open())
                {
                    x.BeginFigure(new Point(a, 0), true, true);
                    x.PolyLineTo(new[] { new Point(w, 0), new Point(w, h - c), new Point(w - c, h), new Point(0, h), new Point(0, a) }, true, false);
                }
                g.Freeze();
                b.Clip = g;
            };
            shape();
            b.SizeChanged += delegate { shape(); };
            // The outline along the cuts is drawn inside the box, over its content, so it moves with the box. (An
            // adorner did not: below a scrolled list's visible part, the layer left it at the list's corner.) Also on
            // a box with no outline yet: a focus or hover trigger may give it one later.
            var inner = b.Child;
            var holder = new Grid();
            b.Child = holder;
            if (inner != null) holder.Children.Add(inner);
            holder.Children.Add(new Cuts(b, tl, br));
        }

        // The outline along a plate's cuts, which its clip takes off the box's own: laid over the whole box, its
        // padding and outline included.
        class Cuts : FrameworkElement
        {
            readonly Border b;
            readonly double tl, br;

            public Cuts(Border b, double tl, double br)
            {
                this.b = b;
                this.tl = tl;
                this.br = br;
                IsHitTestVisible = false;
                Reach();
                // (A trigger changing the box's outline, on focus or hover, changes the cuts' too.)
                foreach (var p in new[] { Border.BorderBrushProperty, Border.BorderThicknessProperty, Border.PaddingProperty })
                    System.ComponentModel.DependencyPropertyDescriptor.FromProperty(p, typeof(Border)).AddValueChanged(b, delegate { Reach(); InvalidateVisual(); });
                b.SizeChanged += delegate { InvalidateVisual(); };
            }

            // Out over the box's padding and outline, to its edges.
            void Reach()
            {
                Thickness p = b.Padding, t = b.BorderThickness;
                Margin = new Thickness(-(p.Left + t.Left), -(p.Top + t.Top), -(p.Right + t.Right), -(p.Bottom + t.Bottom));
            }

            protected override Size MeasureOverride(Size available) { return new Size(0, 0); }

            protected override void OnRender(DrawingContext dc)
            {
                double w = b.ActualWidth, h = b.ActualHeight, t = b.BorderThickness.Left;
                if (t <= 0 || b.BorderBrush == null) return;
                double a = Math.Min(tl, Math.Min(w, h) / 2), c = Math.Min(br, Math.Min(w, h) / 2);
                var pen = new Pen(b.BorderBrush, t);
                // (Half the pen inside the cut, as the box's own line lies inside its edge.)
                double i = t / 2 * 1.4142;
                if (a > 0) dc.DrawLine(pen, new Point(a + i, i * 0.5), new Point(i * 0.5, a + i));
                if (c > 0) dc.DrawLine(pen, new Point(w - c - i, h - i * 0.5), new Point(w - i * 0.5, h - c - i));
            }
        }
    }
}
