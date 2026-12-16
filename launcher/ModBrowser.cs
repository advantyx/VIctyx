// VIctyx launcher: the Get mods tab. The list is PortWatch's (portwatch-vi.xyz/mods), read when the tab is first
// opened: each mod with its source, its latest release and the ports testers say it works on. A mod on GitHub
// installs in one click from its latest release: its files are placed where its layout says (see "Installing"),
// or its own installer or install script runs, after the player says yes, or it goes in apps\ as a program of its
// own. Mods on other sites are left to their own page.
//
// Every download is held to the SHA-256 GitHub gives for the file, and to the release's own checksum file when it
// has one. What was installed, from where and which files, is kept in VIctyx-mods.json in the mods folder, so a
// mod can be turned off (its .dll and .asi files go to "off", its plugins and scripts to "disabled"), updated or
// removed: removing takes away exactly the files it brought (not ones another mod also uses), and runs the
// uninstaller its installer registered.

using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.Globalization;
using System.IO;
using System.IO.Compression;
using System.Linq;
using System.Net;
using System.Security.Cryptography;
using System.Text;
using System.Text.RegularExpressions;
using System.Threading;
using System.Web.Script.Serialization;
using System.Windows;
using System.Windows.Controls;
using Microsoft.Win32;

namespace VIctyx
{
    class FeedMod
    {
        public string Id, Name, Repo, Url, Category, Lead, Licence, Tag, Icon = "", Avatar = "";
        public DateTime Released, Pushed;
        public int Stars, Trending;
        public bool OnOurEngine, Stale, Archived, GitHub;
    }

    class InstalledMod
    {
        public string Id, Name, Repo, Tag, Asset, Sha256, At, Icon;
        // Base "root": Files are relative to VIctyx's folder (older records: to the mods folder). Kind: "files", "setup",
        // "script" or "app"; Run: an app's program; Uninstall: the uninstaller a setup registered.
        public string Base = "", Kind = "", Run = "", Uninstall = "";
        public List<string> Files = new List<string>();
    }

    class ModTrouble : Exception { public ModTrouble(string why) : base(why) { } }

    partial class Launcher
    {
        const string ModFeed = "https://portwatch-vi.xyz/data/mods.json";
        const string ModPage = "https://portwatch-vi.xyz/mods/";
        // The site's own data for each mod's page: the icon its maker set and a one-line summary.
        const string ModLab = "https://portwatch-vi.xyz/api/lab/mods";
        // The port VIctyx's engine comes from, as PortWatch's testers name it.
        const string OurEngine = "cnf";
        const long ModZipMost = 512L << 20;
        const int ModsAtOnce = 40;

        // PortWatch's kinds, in the order the list offers them.
        static readonly string[][] ModKinds =
        {
            new[] { "", "All except launchers" }, new[] { "fun", "Gameplay" }, new[] { "menus", "Trainers and menus" }, new[] { "hooks", "Frameworks" },
            new[] { "graphics", "Graphics" }, new[] { "fixes", "Fixes" }, new[] { "multiplayer", "Multiplayer" },
            new[] { "launchers", "Launchers" }, new[] { "other", "Other" },
        };
        static string KindName(string key) { var k = ModKinds.FirstOrDefault(x => x[0] == key); return k == null ? "" : k[1]; }

        List<FeedMod> feed;
        string feedTrouble = "";
        bool feedBusy, modBusy;
        StackPanel browseList;
        TextBox browseSearch;
        ComboBox browseKind;
        CheckBox browseOurs;
        int browseShown = ModsAtOnce;

        string InstalledFile() { return System.IO.Path.Combine(ModFolders()[0].Key, "VIctyx-mods.json"); }

        List<InstalledMod> InstalledMods()
        {
            var file = InstalledFile();
            if (!File.Exists(file)) return new List<InstalledMod>();
            List<InstalledMod> all;
            try { all = new JavaScriptSerializer().Deserialize<List<InstalledMod>>(File.ReadAllText(file)) ?? new List<InstalledMod>(); }
            catch (Exception) { return new List<InstalledMod>(); }
            foreach (var i in all)
            {
                foreach (var f in new[] { "Base", "Kind", "Run", "Uninstall" }) { var fi = typeof(InstalledMod).GetField(f); if (fi.GetValue(i) == null) fi.SetValue(i, ""); }
                if (i.Files == null) i.Files = new List<string>();
                // (Older records: files in the mods folder, which is mods\ in VIctyx's folder.)
                if (i.Base != "root") { i.Files = i.Files.Select(f => System.IO.Path.Combine("mods", f)).ToList(); i.Base = "root"; }
            }
            return all;
        }

        void InstalledSave(List<InstalledMod> all)
        {
            var file = InstalledFile();
            Directory.CreateDirectory(System.IO.Path.GetDirectoryName(file));
            WritePatiently(file, new JavaScriptSerializer().Serialize(all));
        }

        // --- The list -------------------------------------------------------------------------------------------
        static string Str(Dictionary<string, object> d, string key)
        {
            object v; return d != null && d.TryGetValue(key, out v) && v != null ? Convert.ToString(v, CultureInfo.InvariantCulture) : "";
        }
        static Dictionary<string, object> Obj(Dictionary<string, object> d, string key)
        {
            object v; return d != null && d.TryGetValue(key, out v) ? v as Dictionary<string, object> : null;
        }
        static DateTime When(string s)
        {
            DateTime t; return DateTime.TryParse(s, CultureInfo.InvariantCulture, DateTimeStyles.AdjustToUniversal | DateTimeStyles.AssumeUniversal, out t) ? t : DateTime.MinValue;
        }

        internal static List<FeedMod> ParseFeed(string json)
        {
            var top = new JavaScriptSerializer { MaxJsonLength = 64 << 20 }.Deserialize<Dictionary<string, object>>(json);
            object raw;
            if (top == null || !top.TryGetValue("mods", out raw) || !(raw is System.Collections.ArrayList)) throw new ModTrouble("PortWatch's list is in an unexpected format.");
            var list = new List<FeedMod>();
            foreach (var o in (System.Collections.ArrayList)raw)
            {
                var d = o as Dictionary<string, object>;
                if (d == null || Str(d, "hidden") == "True") continue;
                var gh = Obj(d, "gh");
                var release = Obj(gh, "release");
                var forge = Str(d, "forge");
                var repo = Str(d, "repo");
                var m = new FeedMod
                {
                    Id = Str(d, "id"), Name = Str(d, "name"), Repo = repo, Category = Str(d, "category"),
                    Lead = Str(gh, "lead") != "" ? Str(gh, "lead") : Str(gh, "description"), Licence = Str(gh, "licence"),
                    Tag = Str(release, "tag"), Released = When(Str(release, "at")), Pushed = When(Str(gh, "pushedAt")),
                    Stale = Str(d, "stale") == "True", Archived = Str(gh, "archived") == "True", Avatar = Str(gh, "avatar"),
                    GitHub = forge == "" && Regex.IsMatch(repo, @"^[A-Za-z0-9_.-]+/[A-Za-z0-9_.-]+$"),
                };
                m.Url = forge != "" ? Str(d, "repoUrl") : "https://github.com/" + repo;
                int n;
                if (int.TryParse(Str(gh, "stars"), out n)) m.Stars = n;
                if (int.TryParse(Str(d, "trending"), out n)) m.Trending = n;
                object works;
                if (d.TryGetValue("works", out works) && works is System.Collections.ArrayList)
                    foreach (var w in (System.Collections.ArrayList)works)
                        if (Str(w as Dictionary<string, object>, "build") == OurEngine) m.OnOurEngine = true;
                if (m.Id == "" || m.Name == "" || !m.Url.StartsWith("https://", StringComparison.OrdinalIgnoreCase)) continue;
                list.Add(m);
            }
            return list;
        }

        // Takes each mod's icon and summary from the site's page data. Optional: without it a mod shows its maker's
        // picture and its repository's description.
        internal static void MergeLab(List<FeedMod> list, string json)
        {
            var top = new JavaScriptSerializer { MaxJsonLength = 64 << 20 }.Deserialize<Dictionary<string, object>>(json);
            object raw;
            if (top == null || !top.TryGetValue("mods", out raw) || !(raw is System.Collections.ArrayList)) return;
            var byId = new Dictionary<string, FeedMod>();
            foreach (var m in list) byId[m.Id] = m;
            foreach (var o in (System.Collections.ArrayList)raw)
            {
                var d = o as Dictionary<string, object>;
                FeedMod m;
                if (d == null || !byId.TryGetValue(Str(d, "id"), out m)) continue;
                var icon = Str(d, "iconUrl");
                if (icon.StartsWith("https://", StringComparison.OrdinalIgnoreCase)) m.Icon = icon;
                var summary = Str(d, "summary");
                if (summary != "") m.Lead = summary;
            }
        }

        static string WebText(string url, string accept)
        {
            ServicePointManager.SecurityProtocol |= SecurityProtocolType.Tls12;
            var ask = (HttpWebRequest)WebRequest.Create(url);
            ask.Timeout = 20000; ask.ReadWriteTimeout = 20000; ask.UserAgent = "VIctyx-launcher";
            if (accept != null) ask.Accept = accept;
            using (var answer = ask.GetResponse())
            using (var text = new StreamReader(answer.GetResponseStream(), Encoding.UTF8)) return text.ReadToEnd();
        }

        // Off the window; `then` runs on it afterwards with the trouble's words ("" when none).
        void ModWork(Action work, Action<string> then)
        {
            var thread = new Thread(() =>
            {
                string trouble = "";
                try { work(); }
                catch (Exception e) { trouble = ModWrong(e); }
                window.Dispatcher.BeginInvoke(new Action(() => then(trouble)));
            });
            thread.IsBackground = true;
            thread.Start();
        }

        static string ModWrong(Exception e)
        {
            if (e is ModTrouble) return e.Message;
            var web = e as WebException;
            if (web != null && web.Response is HttpWebResponse)
            {
                var code = (int)((HttpWebResponse)web.Response).StatusCode;
                return code == 403 || code == 429 ? "GitHub rate limit reached. Try again in an hour." : "Site error " + code + ". Try again later.";
            }
            if (web != null) return "Couldn't connect. Check your connection.";
            if (e is UnauthorizedAccessException) return "No permission to write to the mods folder. Move VIctyx out of Program Files.";
            if (e is IOException) return "Couldn't write a file" + (Process.GetProcessesByName("victyx-engine").Length > 0 ? " (close the game first)" : "") + ": " + e.Message;
            return "Failed: " + e.Message;
        }

        void FeedLoad()
        {
            if (feedBusy) return;
            // (--mods-feed <file>, for checks: read at once, so a picture shows the list.)
            if (opts.ContainsKey("mods-feed"))
            {
                try
                {
                    feed = ParseFeed(File.ReadAllText(opts["mods-feed"]));
                    if (opts.ContainsKey("mods-lab")) MergeLab(feed, File.ReadAllText(opts["mods-lab"]));
                }
                catch (Exception e) { feedTrouble = ModWrong(e); }
                BrowseShow();
                return;
            }
            feedBusy = true; feedTrouble = "";
            BrowseShow();
            List<FeedMod> got = null;
            ModWork(() =>
            {
                got = ParseFeed(WebText(ModFeed, "application/json"));
                try { MergeLab(got, WebText(ModLab, "application/json")); } catch (Exception) { }
            }, trouble =>
            {
                feedBusy = false;
                if (trouble == "") feed = got; else feedTrouble = trouble;
                BrowseShow();
            });
        }

        // --- The page -------------------------------------------------------------------------------------------
        void ModBrowserPage()
        {
            Page("Get mods");
            var sec = Section(null);
            var bar = new DockPanel { Margin = new Thickness(0, 12, 0, 12) };
            var site = new Button { Style = (Style)window.FindResource("Ghost"), Content = "PortWatch", Height = 30, Margin = new Thickness(8, 0, 0, 0), ToolTip = "portwatch-vi.xyz/mods" };
            site.Click += delegate { OpenPage(ModPage); };
            var again = new Button { Style = (Style)window.FindResource("Ghost"), Content = "Refresh", Height = 30, Margin = new Thickness(8, 0, 0, 0) };
            again.Click += delegate { FeedLoad(); };
            browseKind = new ComboBox { Style = (Style)window.FindResource("Pick"), Width = 190, Margin = new Thickness(8, 0, 0, 0) };
            foreach (var k in ModKinds) browseKind.Items.Add(k[1]);
            browseKind.SelectedIndex = 0;
            browseKind.SelectionChanged += delegate { browseShown = ModsAtOnce; BrowseShow(); };
            browseSearch = Field(200, 0);
            browseSearch.Width = double.NaN;
            browseSearch.Tag = "Search mods";
            browseSearch.TextChanged += delegate { browseShown = ModsAtOnce; BrowseShow(); };
            foreach (var c in new FrameworkElement[] { site, again, browseKind }) { DockPanel.SetDock(c, Dock.Right); bar.Children.Add(c); }
            bar.Children.Add(browseSearch);
            sec.Children.Add(bar);
            sec.Children.Add(new System.Windows.Shapes.Rectangle { Height = 1, Fill = B("Line"), Opacity = 0.6 });
            browseOurs = new CheckBox { Style = (Style)window.FindResource("Switch"), IsChecked = true };
            browseOurs.Click += delegate { browseShown = ModsAtOnce; BrowseShow(); };
            Option(sec, null, "Confirmed working only", "Unconfirmed mods may cause issues.", browseOurs);
            browseList = Section(null);
            tabs["Get mods"].Checked += delegate { if (feed == null && !feedBusy) FeedLoad(); else BrowseShow(); };
        }

        void OpenPage(string url)
        {
            if (!url.StartsWith("https://", StringComparison.OrdinalIgnoreCase)) return;
            try { Process.Start(new ProcessStartInfo { FileName = url, UseShellExecute = true }); } catch (Exception) { }
        }

        static string Shorter(string s, int most)
        {
            s = Regex.Replace(s ?? "", @"\s+", " ").Trim();
            return s.Length <= most ? s : s.Substring(0, most - 1).TrimEnd() + "…";
        }

        List<FeedMod> BrowseFiltered()
        {
            var words = (browseSearch.Text ?? "").Trim();
            var kind = ModKinds[Math.Max(0, browseKind.SelectedIndex)][0];
            var mine = InstalledMods().Select(i => i.Id).ToList();
            // (Other ports' launchers only when asked for: VIctyx is one.)
            return feed.Where(m => kind == "" ? m.Category != "launchers" : m.Category == kind)
                .Where(m => browseOurs.IsChecked != true || m.OnOurEngine || mine.Contains(m.Id))
                .Where(m => words == "" || (m.Name + " " + m.Lead + " " + m.Repo).IndexOf(words, StringComparison.OrdinalIgnoreCase) >= 0)
                .OrderByDescending(m => mine.Contains(m.Id)).ThenByDescending(m => m.Trending).ThenByDescending(m => m.Stars).ThenBy(m => m.Name, StringComparer.OrdinalIgnoreCase)
                .ToList();
        }

        void BrowseShow()
        {
            if (browseList == null) return;
            browseList.Children.Clear();
            Action<string, string> say = (words, brush) => { var t = Text(words, 12, brush, false); t.Margin = new Thickness(0, 12, 0, 12); browseList.Children.Add(t); };
            if (feedBusy) { say("Loading…", "Dim"); return; }
            if (feed == null) { say(feedTrouble != "" ? "Couldn't load the list. " + feedTrouble : "", feedTrouble != "" ? "Warn" : "Dim"); return; }
            var installed = InstalledMods();
            var shown = BrowseFiltered();
            if (shown.Count == 0) { say("No mods found.", "Dim"); return; }
            foreach (var one in shown.Take(browseShown))
            {
                var m = one;
                var mine = installed.FirstOrDefault(i => i.Id == m.Id);
                var on = mine != null && ModOn(mine);
                var facts = Facts();
                if (mine != null)
                {
                    Fact(facts, "Installed" + (mine.Tag != "" ? " " + mine.Tag : ""), "Good", true);
                    if (!on) Fact(facts, "Off", "Danger", true);
                    if (m.Tag != "" && m.Tag != mine.Tag) Fact(facts, m.Tag + " available", "Warn", true);
                }
                else if (m.Tag != "") Fact(facts, m.Tag, "Faint", false);
                if (KindName(m.Category) != "") Fact(facts, KindName(m.Category), "Faint", false);
                if (m.Stars > 0) Fact(facts, "\u2605 " + m.Stars.ToString("N0", Inv), "Faint", false);
                if (!m.OnOurEngine) Fact(facts, "Unconfirmed", "Warn", false);
                if (m.Archived) Fact(facts, "Archived", "Warn", false);
                else if (m.Stale) Fact(facts, "Inactive", "Warn", false);

                var side = new StackPanel { Width = 108 };
                Func<string, string, Action, Button> button = (words, style, act) =>
                {
                    var b = new Button { Style = (Style)window.FindResource(style), Content = words, Height = 28, Margin = new Thickness(0, 0, 0, 6), IsEnabled = !modBusy };
                    b.Click += delegate { act(); };
                    side.Children.Add(b);
                    return b;
                };
                if (mine == null)
                {
                    if (m.GitHub && m.Tag != "") button("Install", "Action", () => ModInstall(m, null));
                }
                else
                {
                    if (m.GitHub && m.Tag != "" && m.Tag != mine.Tag) button("Update", "Action", () => ModInstall(m, mine));
                    if (mine.Run != "") button("Open", "Ghost", () => ModOpen(mine));
                    if (ModSwitches(mine))
                    {
                        var turn = button(on ? "Turn off" : "Turn on", "Ghost", () => ModTurn(mine, !on));
                        if (on) turn.Foreground = B("Danger");
                    }
                    button("Remove", "Ghost", () => ModRemove(mine));
                }
                button("Source", "Ghost", () => OpenPage(m.Url)).ToolTip = m.Url.Replace("https://", "");
                ModRow(browseList, ModIcon(m.Name, m.Icon, AvatarSmall(m.Avatar)), m.Name, m.Lead, facts, side);
            }
            if (shown.Count > browseShown)
            {
                var more = new Button { Style = (Style)window.FindResource("Ghost"), Content = "Show more (" + (shown.Count - browseShown) + ")", Height = 30, Margin = new Thickness(0, 10, 0, 12), HorizontalAlignment = HorizontalAlignment.Left };
                more.Click += delegate { browseShown += ModsAtOnce; BrowseShow(); };
                browseList.Children.Add(more);
            }
        }

        // --- A mod's row: its icon, name, one or two lines about it, small facts, and its buttons on the right ---
        internal Grid ModRow(StackPanel list, FrameworkElement icon, string title, string lead, Panel facts, FrameworkElement side)
        {
            if (list.Children.Count > 0 && list.Children[list.Children.Count - 1] is Grid)
                list.Children.Add(new System.Windows.Shapes.Rectangle { Height = 1, Fill = B("Line"), Opacity = 0.6 });
            var g = new Grid { Margin = new Thickness(0, 12, 0, 12), Background = System.Windows.Media.Brushes.Transparent };
            g.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
            g.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
            g.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
            icon.VerticalAlignment = VerticalAlignment.Top;
            icon.Margin = new Thickness(0, 2, 14, 0);
            g.Children.Add(icon);
            var texts = new StackPanel { Margin = new Thickness(0, 0, 16, 0), VerticalAlignment = VerticalAlignment.Top };
            texts.Children.Add(Text(title, 14, "Text", true));
            if (!string.IsNullOrEmpty(lead))
            {
                var d = Text(Regex.Replace(lead, @"\s+", " ").Trim(), 12, "Dim", false);
                d.Margin = new Thickness(0, 3, 0, 0); d.MaxHeight = 34; d.TextTrimming = TextTrimming.CharacterEllipsis; d.ToolTip = lead;
                texts.Children.Add(d);
            }
            if (facts != null && facts.Children.Count > 0) { facts.Margin = new Thickness(0, 6, 0, 0); texts.Children.Add(facts); }
            Grid.SetColumn(texts, 1);
            g.Children.Add(texts);
            if (side != null) { side.VerticalAlignment = VerticalAlignment.Top; Grid.SetColumn(side, 2); g.Children.Add(side); }
            list.Children.Add(g);
            return g;
        }

        internal WrapPanel Facts() { return new WrapPanel(); }

        // One fact, after a dot when it is not the first.
        internal void Fact(WrapPanel facts, string words, string brush, bool bold)
        {
            if (facts.Children.Count > 0) facts.Children.Add(Text("  \u00B7  ", 11.5, "Faint", false));
            facts.Children.Add(Text(words, 11.5, brush, bold));
        }

        // A GitHub picture at the size a row shows it.
        static string AvatarSmall(string url)
        {
            if (string.IsNullOrEmpty(url) || !url.StartsWith("https://avatars.githubusercontent.com/", StringComparison.OrdinalIgnoreCase)) return url ?? "";
            return url + (url.Contains("?") ? "&" : "?") + "s=88";
        }

        // Pictures already shown, and addresses that gave none, while the launcher is open.
        readonly Dictionary<string, System.Windows.Media.ImageSource> modIcons = new Dictionary<string, System.Windows.Media.ImageSource>();
        readonly HashSet<string> modIconsFailed = new HashSet<string>();

        // A picture from `url` for a row, through a cache in the data folder; `done` gets it on the window's thread,
        // or null where there is none. Downloads are at most 2 MB and each address is asked for once at a time.
        readonly Dictionary<string, List<Action<System.Windows.Media.ImageSource>>> iconsWaiting = new Dictionary<string, List<Action<System.Windows.Media.ImageSource>>>();

        void IconGet(string url, Action<System.Windows.Media.ImageSource> done)
        {
            System.Windows.Media.ImageSource have;
            if (modIcons.TryGetValue(url, out have)) { done(have); return; }
            if (modIconsFailed.Contains(url)) { done(null); return; }
            List<Action<System.Windows.Media.ImageSource>> waiting;
            if (iconsWaiting.TryGetValue(url, out waiting)) { waiting.Add(done); return; }
            iconsWaiting[url] = new List<Action<System.Windows.Media.ImageSource>> { done };
            // (No cache where the data folder is not known yet: the picture is only downloaded.)
            string dir = null;
            try { dir = System.IO.Path.Combine(DataDir(), "cache", "mod-icons"); } catch (Exception) { }
            ThreadPool.QueueUserWorkItem(delegate
            {
                System.Windows.Media.ImageSource got = null;
                try
                {
                    string name;
                    using (var sha = SHA256.Create()) name = BitConverter.ToString(sha.ComputeHash(Encoding.UTF8.GetBytes(url))).Replace("-", "").Substring(0, 32);
                    var file = dir == null ? null : System.IO.Path.Combine(dir, name);
                    byte[] bytes;
                    if (file != null && File.Exists(file)) bytes = File.ReadAllBytes(file);
                    else
                    {
                        ServicePointManager.SecurityProtocol |= SecurityProtocolType.Tls12;
                        var ask = (HttpWebRequest)WebRequest.Create(url);
                        ask.Timeout = 15000; ask.ReadWriteTimeout = 15000; ask.UserAgent = "VIctyx-launcher";
                        using (var answer = ask.GetResponse())
                        using (var from = answer.GetResponseStream())
                        using (var into = new MemoryStream())
                        {
                            var buffer = new byte[65536];
                            int n;
                            while ((n = from.Read(buffer, 0, buffer.Length)) > 0)
                            {
                                into.Write(buffer, 0, n);
                                if (into.Length > (2 << 20)) throw new ModTrouble("too large");
                            }
                            bytes = into.ToArray();
                        }
                        if (file != null) try { Directory.CreateDirectory(dir); File.WriteAllBytes(file, bytes); } catch (Exception) { }
                    }
                    var bi = new System.Windows.Media.Imaging.BitmapImage();
                    bi.BeginInit();
                    bi.StreamSource = new MemoryStream(bytes);
                    bi.DecodePixelWidth = 88;
                    bi.CacheOption = System.Windows.Media.Imaging.BitmapCacheOption.OnLoad;
                    bi.EndInit();
                    bi.Freeze();
                    got = bi;
                }
                catch (Exception) { got = null; }
                window.Dispatcher.BeginInvoke(new Action(() =>
                {
                    if (got != null) modIcons[url] = got; else modIconsFailed.Add(url);
                    List<Action<System.Windows.Media.ImageSource>> all;
                    if (!iconsWaiting.TryGetValue(url, out all)) return;
                    iconsWaiting.Remove(url);
                    foreach (var d in all) d(got);
                }));
            });
        }

        // A mod's icon: the first of `urls` that loads, else the first letter of its name on a tile of its own colour.
        internal FrameworkElement ModIcon(string name, params string[] urls)
        {
            int hue = 0;
            foreach (var ch in name ?? "") hue = (hue * 31 + ch) & 0xFFFF;
            var tints = new[] { "#3A2560", "#4A2350", "#502B30", "#2B3560", "#24464A", "#41402A" };
            var box = new Border { Width = 44, Height = 44, CornerRadius = new CornerRadius(8), Background = new System.Windows.Media.SolidColorBrush((System.Windows.Media.Color)System.Windows.Media.ColorConverter.ConvertFromString(tints[hue % tints.Length])) };
            var letter = Text(string.IsNullOrEmpty(name) ? "?" : name.Substring(0, 1).ToUpperInvariant(), 18, "Text", true);
            letter.HorizontalAlignment = HorizontalAlignment.Center; letter.VerticalAlignment = VerticalAlignment.Center;
            box.Child = letter;
            var list = (urls ?? new string[0]).Where(u => !string.IsNullOrEmpty(u) && u.StartsWith("https://", StringComparison.OrdinalIgnoreCase)).ToList();
            Action<System.Windows.Media.ImageSource> show = src =>
            {
                var img = new System.Windows.Controls.Image { Source = src, Stretch = System.Windows.Media.Stretch.UniformToFill };
                System.Windows.Media.RenderOptions.SetBitmapScalingMode(img, System.Windows.Media.BitmapScalingMode.HighQuality);
                box.Background = B("Card");
                box.Child = img;
            };
            Action<int> next = null;
            next = i =>
            {
                if (i >= list.Count) return;
                var url = list[i];
                IconGet(url, src => { if (src != null) show(src); else next(i + 1); });
            };
            // (After the window is built: the Mods tab makes its rows before the data folder's box exists.)
            window.Dispatcher.BeginInvoke(new Action(() => next(0)), System.Windows.Threading.DispatcherPriority.Background);
            return box;
        }

        void ModSay(string words, bool trouble)
        {
            var note = Find<TextBlock>("Note");
            note.Text = words; note.ToolTip = words;
            note.Foreground = B(trouble ? "Warn" : "Faint");
        }

        // --- Installing -----------------------------------------------------------------------------------------
        // A mod goes in one of four ways, the first that fits:
        //   files   its .dll, .asi or .luau files, or a zip laid out like a folder they go in (the mods folder, bin's
        //           plugins and scripts folders, or VIctyx's own folder with bin\ and mods\), are placed and recorded;
        //   setup   its own installer runs;
        //   script  its zip's install script runs, from a folder of its own that is deleted after;
        //   app     a program of its own (launchers, editors, overlays) goes in apps\<mod> and opens from here.
        // Whatever a setup or script adds to VIctyx's folder is recorded, as is the uninstaller a setup registers, so
        // Remove can undo it. Launchers and other programs of their own never have files placed in the game's folders.
        internal class ReleaseFile { public string Name, Url, Sha256; public long Size; }

        static List<ReleaseFile> ReleaseFiles(string json)
        {
            var d = new JavaScriptSerializer().Deserialize<Dictionary<string, object>>(json);
            var list = new List<ReleaseFile>();
            object assets;
            if (d == null || !d.TryGetValue("assets", out assets) || !(assets is System.Collections.ArrayList)) return list;
            foreach (var o in (System.Collections.ArrayList)assets)
            {
                var a = o as Dictionary<string, object>;
                long size;
                long.TryParse(Str(a, "size"), out size);
                var digest = Str(a, "digest");
                list.Add(new ReleaseFile
                {
                    Name = Str(a, "name"), Url = Str(a, "browser_download_url"), Size = size,
                    Sha256 = digest.StartsWith("sha256:", StringComparison.OrdinalIgnoreCase) ? digest.Substring(7).ToLowerInvariant() : "",
                });
            }
            return list;
        }

        static bool NotForWindows(string name)
        {
            return Regex.IsMatch(name, @"(source|src|sdk|linux|macos|darwin|debug|symbols|\.pdb|ps5|playstation|\.tar|\.appimage|\.deb|\.rpm)", RegexOptions.IgnoreCase);
        }
        static bool IsSetup(string name) { return Regex.IsMatch(name, @"(setup|install|instalador)[^\\/]*\.(exe|msi)$", RegexOptions.IgnoreCase); }
        static bool IsProgram(string name) { return Regex.IsMatch(name, @"\.(exe|msi)$", RegexOptions.IgnoreCase); }
        static bool IsScript(string name) { return name.EndsWith(".luau", StringComparison.OrdinalIgnoreCase); }
        // Programs of their own: never placed in the game's folders.
        static bool OwnProgram(string category) { return category == "launchers"; }

        // Which of a release's files to download, and the way they go in ("files", "setup", "app", or "zip": decided
        // once it is opened). Null with the reason when nothing fits.
        internal static List<ReleaseFile> ModPick(List<ReleaseFile> files, string category, out string way, out string why)
        {
            why = ""; way = "";
            var usable = files.Where(f => !NotForWindows(f.Name)).ToList();
            var setups = usable.Where(f => IsProgram(f.Name)).OrderBy(f => IsSetup(f.Name) ? 0 : 1).ToList();
            var bare = usable.Where(f => IsModFile(f.Name) || IsScript(f.Name)).ToList();
            var zips = usable.Where(f => f.Name.EndsWith(".zip", StringComparison.OrdinalIgnoreCase)).ToList();
            if (zips.Count > 1)
            {
                // (One per port: the one for LarpCity's line, as VIctyx's engine; else not one for another port.)
                Func<Func<ReleaseFile, bool>, bool> narrow = keep => { var k = zips.Where(keep).ToList(); if (k.Count > 0) zips = k; return k.Count > 0; };
                if (!narrow(f => Regex.IsMatch(f.Name, @"larp|cnf", RegexOptions.IgnoreCase)))
                    narrow(f => !Regex.IsMatch(f.Name, @"victory|darner|vodka|easysetup|standalone", RegexOptions.IgnoreCase));
                narrow(f => Regex.IsMatch(f.Name, @"win|x64", RegexOptions.IgnoreCase));
            }
            // (A multiplayer client with its own installer: that sets it up, not its loose files.)
            var ownSetup = setups.Count > 0 && IsSetup(setups[0].Name) && (category == "multiplayer" || OwnProgram(category));
            if (!ownSetup && !OwnProgram(category) && bare.Count > 0) { way = "files"; return bare; }
            if (!ownSetup && zips.Count > 0) { way = "zip"; return zips.Take(1).ToList(); }
            if (setups.Count > 0) { way = IsSetup(setups[0].Name) ? "setup" : "app"; return setups.Take(1).ToList(); }
            if (zips.Count > 0) { way = "zip"; return zips.Take(1).ToList(); }
            why = "its release has nothing for Windows to install.";
            return null;
        }

        // The release's own checksums (SHA256SUMS*.txt, or <file>.sha256): file name to SHA-256.
        static Dictionary<string, string> ReleaseSums(List<ReleaseFile> files, Func<ReleaseFile, string> read)
        {
            var sums = new Dictionary<string, string>(StringComparer.OrdinalIgnoreCase);
            foreach (var f in files.Where(f => f.Size < (1 << 20) && Regex.IsMatch(f.Name, @"(sha256sums.*\.txt|\.sha256)$", RegexOptions.IgnoreCase)))
            {
                var text = read(f);
                foreach (var line in text.Split('\n'))
                {
                    var m = Regex.Match(line.Trim(), @"^([0-9a-fA-F]{64})(?:\s+\*?(.+))?$");
                    if (!m.Success) continue;
                    var name = m.Groups[2].Success ? m.Groups[2].Value.Trim() : Regex.Replace(f.Name, @"\.sha256$", "", RegexOptions.IgnoreCase);
                    sums[System.IO.Path.GetFileName(name)] = m.Groups[1].Value.ToLowerInvariant();
                }
            }
            return sums;
        }

        string ReleaseJson(string repo)
        {
            // (--mod-releases <folder>, for checks: <owner>_<name>.json in it.)
            if (opts.ContainsKey("mod-releases")) return File.ReadAllText(System.IO.Path.Combine(opts["mod-releases"], repo.Replace('/', '_') + ".json"));
            return WebText("https://api.github.com/repos/" + repo + "/releases/latest", "application/vnd.github+json");
        }

        // One release file to `to`, held to its size and its SHA-256s.
        void ModFetch(ReleaseFile f, string to, string sum)
        {
            ServicePointManager.SecurityProtocol |= SecurityProtocolType.Tls12;
            Stream from;
            WebResponse answer = null;
            // (--mod-files <folder>, for checks: the files are taken from there, held to the same checks.)
            if (opts.ContainsKey("mod-files")) from = File.OpenRead(System.IO.Path.Combine(opts["mod-files"], f.Name));
            else
            {
                if (!f.Url.StartsWith("https://", StringComparison.OrdinalIgnoreCase)) throw new ModTrouble("Unsafe download address.");
                var ask = (HttpWebRequest)WebRequest.Create(f.Url);
                ask.Timeout = 30000; ask.ReadWriteTimeout = 30000; ask.UserAgent = "VIctyx-launcher";
                answer = ask.GetResponse();
                from = answer.GetResponseStream();
            }
            using (answer)
            using (from)
            using (var sha = SHA256.Create())
            {
                using (var file = File.Create(to))
                {
                    var some = new byte[1 << 16];
                    long had = 0; int n;
                    while ((n = from.Read(some, 0, some.Length)) > 0)
                    {
                        had += n;
                        if (had > ModZipMost || (f.Size > 0 && had > f.Size)) throw new ModTrouble("Download was larger than expected and was deleted.");
                        file.Write(some, 0, n);
                        sha.TransformBlock(some, 0, n, null, 0);
                    }
                    sha.TransformFinalBlock(some, 0, 0);
                    var got = string.Concat(sha.Hash.Select(b => b.ToString("x2")));
                    if (f.Size > 0 && had != f.Size) throw new ModTrouble("Download interrupted. Try again.");
                    if ((f.Sha256 != "" && got != f.Sha256) || (sum != null && got != sum)) throw new ModTrouble("Download failed verification and was deleted.");
                }
            }
        }

        // VIctyx's folder (the one with bin\ and mods\), and bin's path inside it.
        string GameRoot() { return System.IO.Path.GetDirectoryName(binDir) ?? root; }
        string BinRel()
        {
            var r = GameRoot().TrimEnd('\\');
            return binDir.StartsWith(r + "\\", StringComparison.OrdinalIgnoreCase) ? binDir.Substring(r.Length + 1).TrimEnd('\\') : "bin";
        }

        // Where a folder of a zip goes, by what is in it: "root" (bin\ and mods\ as in VIctyx's folder), "bin" (plugins\
        // and scripts\, as beside the game's program), "mods" (.dll or .asi files at its top) or "scripts" (.luau files).
        internal static string ZipPlace(List<string> rel)
        {
            Func<string, string> top = r => r.Contains("/") ? r.Substring(0, r.IndexOf('/')).ToLowerInvariant() : "";
            Func<string, bool> payload = r => IsModFile(r) || IsScript(r);
            var tops = rel.Where(r => !r.Contains("/")).ToList();
            if (rel.Any(r => (top(r) == "bin" || top(r) == "mods") && payload(r))) return "root";
            if (rel.Any(r => (top(r) == "plugins" || top(r) == "scripts") && payload(r))) return "bin";
            if (tops.Any(r => IsModFile(r)) && !tops.Any(r => IsProgram(r))) return "mods";
            if (tops.Any(r => IsScript(r))) return "scripts";
            return null;
        }

        // A zip's files with the folders every file is in taken off, and how they go in: where (ZipPlace), and the
        // folder of the zip that goes there ("" for all of it; else one folder down, such as payload\). Null where = none.
        internal static List<string> ZipPaths(ZipArchive zip, out string strip)
        {
            var paths = zip.Entries.Where(e => e.Name != "").Select(e => e.FullName.Replace('\\', '/')).ToList();
            strip = "";
            while (true)
            {
                var s = strip;
                var first = paths.Select(p => p.Substring(s.Length)).Select(p => p.IndexOf('/') > 0 ? p.Substring(0, p.IndexOf('/') + 1) : null).Distinct().ToList();
                if (first.Count != 1 || first[0] == null) break;
                strip += first[0];
            }
            var cut = strip.Length;
            return paths.Select(p => p.Substring(cut)).ToList();
        }

        internal static string ZipWay(List<string> rel, bool ownProgram, out string inner, out string place)
        {
            inner = ""; place = null;
            if (!ownProgram)
            {
                place = ZipPlace(rel);
                if (place != null) return "files";
                var found = rel.Where(r => r.Contains("/")).Select(r => r.Substring(0, r.IndexOf('/'))).Distinct(StringComparer.OrdinalIgnoreCase)
                    .Select(d => new { d, w = ZipPlace(rel.Where(r => r.StartsWith(d + "/", StringComparison.OrdinalIgnoreCase)).Select(r => r.Substring(d.Length + 1)).ToList()) })
                    .Where(x => x.w != null).ToList();
                if (found.Count == 1) { inner = found[0].d; place = found[0].w; return "files"; }
            }
            Func<string, int> depth = r => r.Count(c => c == '/');
            var setup = rel.Where(r => IsSetup(r) && !NotForWindows(r)).OrderBy(depth).FirstOrDefault();
            if (setup != null) { inner = setup; return "setup"; }
            var scripts = rel.Where(r => Regex.IsMatch(r, @"(^|/)[^/]*(install|setup|instalar)[^/]*\.(bat|cmd|ps1)$", RegexOptions.IgnoreCase) && !NotForWindows(r)).OrderBy(depth).ToList();
            var script = scripts.FirstOrDefault(r => Regex.IsMatch(r, @"larp|cnf", RegexOptions.IgnoreCase)) ?? scripts.FirstOrDefault(r => !Regex.IsMatch(r, @"uninstall|vodka|victory|darner", RegexOptions.IgnoreCase));
            if (script != null && !ownProgram) { inner = script; return "script"; }
            // (The program itself, not its uninstaller, crash reporter, updater or server, unless it is only that.)
            var exes = rel.Where(r => r.EndsWith(".exe", StringComparison.OrdinalIgnoreCase) && !NotForWindows(r)).OrderBy(depth).ToList();
            var app = exes.FirstOrDefault(r => !Regex.IsMatch(r, @"(unins|crash|update|helper|server)[^/]*\.exe$", RegexOptions.IgnoreCase))
                ?? exes.FirstOrDefault(r => !Regex.IsMatch(r, @"(unins|server)[^/]*\.exe$", RegexOptions.IgnoreCase));
            if (app != null) { inner = app; return "app"; }
            if (script != null) { inner = script; return "script"; }
            return null;
        }

        static readonly Regex NotRuntime = new Regex(@"^(source|src|sdk|docs?|examples?|licenses?|tools|include|mc-src|screenshots?|images?|media)/", RegexOptions.IgnoreCase);

        // Zip path (below `inner`) to where it goes, relative to VIctyx's folder ("" to leave it out).
        string ZipTarget(string rel, string place, string modId)
        {
            var bin = BinRel();
            var isTop = !rel.Contains("/");
            var win = rel.Replace('/', '\\');
            if (isTop && IsDoc(win)) return System.IO.Path.Combine("mods", "docs", modId, win);
            switch (place)
            {
                case "root":
                    var t = rel.Contains("/") ? rel.Substring(0, rel.IndexOf('/')).ToLowerInvariant() : "";
                    if (t == "mods") return win;
                    if (t == "bin") return bin + win.Substring(3);
                    return "";
                case "bin":
                    if (NotRuntime.IsMatch(rel) || (isTop && Regex.IsMatch(rel, @"\.(bat|cmd|ps1|sh|exe|msi)$", RegexOptions.IgnoreCase))) return "";
                    return System.IO.Path.Combine(bin, win);
                case "scripts":
                    if (NotRuntime.IsMatch(rel) || (isTop && !IsScript(rel))) return "";
                    return System.IO.Path.Combine(bin, "scripts", win);
                default:
                    return System.IO.Path.Combine("mods", win);
            }
        }

        // A file a mod brought that can be switched off, and where it goes when off; null when it can't.
        string OffPath(string rel)
        {
            var dir = System.IO.Path.GetDirectoryName(rel) ?? "";
            var name = System.IO.Path.GetFileName(rel);
            var bin = BinRel();
            if ((dir.Equals("mods", StringComparison.OrdinalIgnoreCase) || dir.Equals(bin + "\\mods", StringComparison.OrdinalIgnoreCase)) && IsModFile(name)) return System.IO.Path.Combine(dir, "off", name);
            if (dir.Equals(bin + "\\plugins", StringComparison.OrdinalIgnoreCase) && IsModFile(name)) return System.IO.Path.Combine(dir, "disabled", name);
            if (dir.Equals(bin + "\\scripts", StringComparison.OrdinalIgnoreCase) && IsScript(name)) return System.IO.Path.Combine(dir, "disabled", name);
            return null;
        }

        // A folder of its own for a download that runs, deleted after.
        string Staging(string id)
        {
            string at;
            try { at = System.IO.Path.Combine(DataDir(), "cache", "mod-setup"); } catch (Exception) { at = System.IO.Path.Combine(System.IO.Path.GetTempPath(), "VIctyx-mod-setup"); }
            var dir = System.IO.Path.Combine(at, id + "-" + Guid.NewGuid().ToString("N").Substring(0, 8));
            Directory.CreateDirectory(dir);
            return dir;
        }

        // The files below VIctyx's folder (relative), to see what a setup or script added.
        HashSet<string> TreeFiles()
        {
            var at = GameRoot().TrimEnd('\\');
            var all = new HashSet<string>(StringComparer.OrdinalIgnoreCase);
            var dirs = new Stack<string>(); dirs.Push(at);
            while (dirs.Count > 0 && all.Count < 300000)
            {
                var d = dirs.Pop();
                try
                {
                    foreach (var f in Directory.EnumerateFiles(d)) all.Add(f.Substring(at.Length + 1));
                    foreach (var s in Directory.EnumerateDirectories(d))
                        if (!Regex.IsMatch(System.IO.Path.GetFileName(s), @"^(cache|shadercache|DxcCache|\.getting)$", RegexOptions.IgnoreCase)) dirs.Push(s);
                }
                catch (Exception) { }
            }
            return all;
        }

        // The programs Windows lists to uninstall: key to its uninstall command.
        static Dictionary<string, string> Uninstallers()
        {
            var all = new Dictionary<string, string>(StringComparer.OrdinalIgnoreCase);
            foreach (var hive in new[] { RegistryHive.CurrentUser, RegistryHive.LocalMachine })
                foreach (var view in new[] { RegistryView.Registry64, RegistryView.Registry32 })
                    try
                    {
                        using (var top = RegistryKey.OpenBaseKey(hive, view))
                        using (var list = top.OpenSubKey(@"Software\Microsoft\Windows\CurrentVersion\Uninstall"))
                            if (list != null)
                                foreach (var name in list.GetSubKeyNames())
                                    using (var k = list.OpenSubKey(name))
                                    {
                                        var cmd = k == null ? null : k.GetValue("UninstallString") as string;
                                        if (!string.IsNullOrEmpty(cmd)) all[hive + "\\" + view + "\\" + name] = (k.GetValue("DisplayName") as string ?? name) + "\n" + cmd;
                                    }
                    }
                    catch (Exception) { }
            return all;
        }

        // Runs a mod's installer or script and waits for it: the files it added to VIctyx's folder, and the uninstaller
        // it registered ("" when none).
        List<string> RunAndSee(string file, string folder, string modName, out string uninstall)
        {
            var before = TreeFiles();
            var keysBefore = Uninstallers();
            var psi = file.EndsWith(".ps1", StringComparison.OrdinalIgnoreCase)
                ? new ProcessStartInfo("powershell.exe", "-NoProfile -ExecutionPolicy Bypass -File \"" + file + "\"") { UseShellExecute = false }
                : Regex.IsMatch(file, @"\.(bat|cmd)$", RegexOptions.IgnoreCase)
                ? new ProcessStartInfo("cmd.exe", "/c \"\"" + file + "\"\"") { UseShellExecute = false }
                : new ProcessStartInfo(file) { UseShellExecute = true };
            psi.WorkingDirectory = folder;
            // (VIctyx's folder, for installers that look for it.)
            Environment.SetEnvironmentVariable("VICTYX_FOLDER", GameRoot());
            using (var p = Process.Start(psi)) { if (p != null) p.WaitForExit(); }
            Thread.Sleep(1500);
            var after = TreeFiles();
            var added = after.Where(f => !before.Contains(f)).OrderBy(f => f).ToList();
            var keysAfter = Uninstallers();
            var fresh = keysAfter.Where(k => !keysBefore.ContainsKey(k.Key)).Select(k => k.Value).ToList();
            var words = modName.ToLowerInvariant().Split(new[] { ' ', '-', '_' }, StringSplitOptions.RemoveEmptyEntries);
            var pick = fresh.FirstOrDefault(v => words.Any(w => w.Length > 2 && v.Split('\n')[0].ToLowerInvariant().Contains(w))) ?? fresh.FirstOrDefault();
            uninstall = pick == null ? "" : pick.Split('\n')[1];
            return added;
        }

        // Asks on the window's thread; yes without asking in --mod-check.
        bool ModAsk(string text)
        {
            if (opts.ContainsKey("mod-check")) return true;
            var yes = false;
            window.Dispatcher.Invoke(new Action(() =>
            {
                yes = MessageBox.Show(window, text, "VIctyx", MessageBoxButton.YesNo, MessageBoxImage.Question) == MessageBoxResult.Yes;
            }));
            return yes;
        }

        void CopyGameFolder()
        {
            if (opts.ContainsKey("mod-check")) return;
            var at = GameRoot();
            window.Dispatcher.Invoke(new Action(() => { try { Clipboard.SetText(at); } catch (Exception) { } }));
        }

        const string AskFiles = "\n\nMods run with full access to the game and your PC. Only install mods you trust.";
        const string AskRuns = "\n\nIt runs with full access to your PC. If it asks for the game folder, press Ctrl+V to paste VIctyx's folder.";

        // Downloads, checks and puts in place one release of `m` (in place of `old`): what to say, or a ModTrouble.
        // Null when the player said no.
        string ModInstallWork(FeedMod m, InstalledMod old)
        {
            var gameRoot = GameRoot();
            var files = ReleaseFiles(ReleaseJson(m.Repo));
            string way, why;
            var pick = ModPick(files, m.Category, out way, out why);
            if (pick == null) throw new ModTrouble("Can't install " + m.Name + ": " + why);
            var by = m.Repo.Split('/')[0];
            if (old == null && (way == "files" || way == "zip") && !ModAsk("Install " + m.Name + " by " + by + "?" + AskFiles)) return null;
            if (old == null && way == "app" && !ModAsk("Install " + m.Name + " by " + by + "?\n\nIt's a program of its own, opened from here." + AskFiles)) return null;
            if (way == "setup" && !ModAsk((old == null ? "Install " : "Update ") + m.Name + " by " + by + "?\n\nIts own installer opens." + AskRuns)) return null;
            var sums = ReleaseSums(files, f =>
            {
                var temp = System.IO.Path.GetTempFileName();
                try { ModFetch(f, temp, null); return File.ReadAllText(temp); } finally { File.Delete(temp); }
            });
            var work = Staging(m.Id);
            try
            {
                // Everything is downloaded and checked first; VIctyx's folder changes only after.
                var plan = new Dictionary<string, string>(StringComparer.OrdinalIgnoreCase);
                string sha = "", run = "", runFile = "";
                foreach (var f in pick)
                {
                    string sum; sums.TryGetValue(f.Name, out sum);
                    var got = System.IO.Path.Combine(work, f.Name);
                    ModFetch(f, got, sum);
                    sha = pick.Count > 1 ? "" : f.Sha256 != "" ? f.Sha256 : sum ?? "";
                    if (way == "files") { plan[IsScript(f.Name) ? System.IO.Path.Combine(BinRel(), "scripts", f.Name) : System.IO.Path.Combine("mods", f.Name)] = got; continue; }
                    if (way == "setup") { runFile = got; continue; }
                    if (way == "app") { plan[System.IO.Path.Combine("apps", m.Id, f.Name)] = got; run = System.IO.Path.Combine("apps", m.Id, f.Name); continue; }
                    // A zip: how it goes in is in its layout.
                    var unpacked = System.IO.Path.Combine(work, "unpacked");
                    using (var zip = ZipFile.OpenRead(got))
                    {
                        string strip, inner, place;
                        var rel = ZipPaths(zip, out strip);
                        if (rel.Count == 0) throw new ModTrouble("Can't install " + m.Name + ": its zip is empty.");
                        if (rel.Any(r => r.Split('/').Contains("..") || r.StartsWith("/") || r.Contains(":"))) throw new ModTrouble("Can't install " + m.Name + ": its zip has unsafe paths.");
                        if (zip.Entries.Sum(e => e.Length) > ModZipMost) throw new ModTrouble("Can't install " + m.Name + ": its zip is over 512 MB.");
                        way = ZipWay(rel, OwnProgram(m.Category), out inner, out place);
                        if (way == null) throw new ModTrouble("Can't install " + m.Name + ": no files for VIctyx. See its page.");
                        if (way == "app" && old == null && !ModAsk(m.Name + " is a program of its own, opened from here.\n\nInstall it?" + AskFiles)) return null;
                        if ((way == "setup" || way == "script") && !ModAsk((old == null ? "Install " : "Update ") + m.Name + "?\n\nIt installs with its own " + (way == "setup" ? "installer." : "script.") + AskRuns)) return null;
                        foreach (var e in zip.Entries.Where(e => e.Name != ""))
                        {
                            var r = e.FullName.Replace('\\', '/').Substring(strip.Length);
                            string to;
                            if (way == "files")
                            {
                                if (inner != "" && !r.StartsWith(inner + "/", StringComparison.OrdinalIgnoreCase)) continue;
                                to = ZipTarget(inner != "" ? r.Substring(inner.Length + 1) : r, place, m.Id);
                            }
                            else if (way == "app")
                            {
                                // (The program's own folder within the zip, all of it.)
                                var home = inner.Contains("/") ? inner.Substring(0, inner.LastIndexOf('/') + 1) : "";
                                if (!r.StartsWith(home, StringComparison.OrdinalIgnoreCase)) continue;
                                to = System.IO.Path.Combine("apps", m.Id, r.Substring(home.Length).Replace('/', '\\'));
                            }
                            else to = r.Replace('/', '\\');
                            if (to == "") continue;
                            var at = System.IO.Path.Combine(unpacked, to);
                            Directory.CreateDirectory(System.IO.Path.GetDirectoryName(at));
                            e.ExtractToFile(at, true);
                            if (way == "setup" || way == "script") continue;
                            plan[to] = at;
                        }
                        if (way == "app") { var home = inner.Contains("/") ? inner.Substring(0, inner.LastIndexOf('/') + 1) : ""; run = System.IO.Path.Combine("apps", m.Id, inner.Substring(home.Length).Replace('/', '\\')); }
                        if (way == "setup" || way == "script") runFile = System.IO.Path.Combine(unpacked, inner.Replace('/', '\\'));
                    }
                    if (way == "files" && plan.Count == 0) throw new ModTrouble("Can't install " + m.Name + ": no files for VIctyx. See its page.");
                }

                var all = InstalledMods();
                var record = new InstalledMod
                {
                    Id = m.Id, Name = m.Name, Repo = m.Repo, Tag = m.Tag, Icon = m.Icon != "" ? m.Icon : AvatarSmall(m.Avatar), Asset = string.Join(", ", pick.Select(f => f.Name)),
                    Sha256 = sha, At = DateTime.UtcNow.ToString("u", Inv), Base = "root", Kind = way, Run = run,
                };
                if (way == "setup" || way == "script")
                {
                    // Its own installer: what it adds to VIctyx's folder is recorded, with any uninstaller it registers.
                    CopyGameFolder();
                    string uninstall;
                    var added = RunAndSee(runFile, System.IO.Path.GetDirectoryName(runFile), m.Name, out uninstall);
                    record.Files = (old != null ? old.Files : new List<string>()).Concat(added).Distinct(StringComparer.OrdinalIgnoreCase).ToList();
                    record.Uninstall = uninstall != "" ? uninstall : old != null ? old.Uninstall : "";
                    all.RemoveAll(i => i.Id == m.Id);
                    all.Add(record);
                    InstalledSave(all);
                    return m.Name + " " + m.Tag + (added.Count > 0 || uninstall != "" ? " installed." : ": its installer finished.");
                }

                var others = all.Where(i => old == null || i.Id != old.Id).SelectMany(i => i.Files.SelectMany(f => new[] { f, OffPath(f) })).Where(f => f != null).ToList();
                var shared = new List<string>();
                var keptLoader = "";
                foreach (var rel in plan.Keys.ToList())
                {
                    var owned = others.Any(o => string.Equals(o, rel, StringComparison.OrdinalIgnoreCase));
                    var mine = old != null && old.Files.Any(o => string.Equals(o, rel, StringComparison.OrdinalIgnoreCase));
                    var off = OffPath(rel);
                    var there = File.Exists(System.IO.Path.Combine(gameRoot, rel)) || (off != null && File.Exists(System.IO.Path.Combine(gameRoot, off)));
                    if (!owned && (mine || !there)) continue;
                    // The mod itself can't be in two places; a library or data file several mods ship (ViceHook.dll,
                    // a loader) stays as it is, shared.
                    if (rel.EndsWith(".asi", StringComparison.OrdinalIgnoreCase) || IsScript(rel))
                        throw new ModTrouble("Not installed: " + rel + (owned ? " belongs to another mod." : " is already there."));
                    plan.Remove(rel);
                    if (owned) shared.Add(rel);
                    if (Regex.IsMatch(System.IO.Path.GetFileName(rel), @"^(xinput1_[34]|xinput9_1_0|version|dxgi|dinput8|winmm|d3d12)\.dll$", RegexOptions.IgnoreCase)) keptLoader = rel;
                }
                var wasOff = old != null && !ModOn(old);
                if (old != null) ModFilesDelete(old);
                var placed = new List<string>();
                try
                {
                    foreach (var p in plan)
                    {
                        var off = wasOff ? OffPath(p.Key) : null;
                        var to = System.IO.Path.Combine(gameRoot, off ?? p.Key);
                        Directory.CreateDirectory(System.IO.Path.GetDirectoryName(to));
                        File.Copy(p.Value, to, true);
                        placed.Add(p.Key);
                    }
                    record.Files = placed.Concat(shared).ToList();
                    all.RemoveAll(i => i.Id == m.Id);
                    all.Add(record);
                    InstalledSave(all);
                }
                catch (Exception)
                {
                    // (Not recorded, so not left: an unrecorded file would stand in the way of installing it again.)
                    ModFilesDelete(new InstalledMod { Files = placed });
                    throw;
                }
                if (way == "app") return m.Name + " " + m.Tag + (old == null ? " installed. Open it from its row." : " updated.");
                var note = keptLoader == "" ? "" : " Kept the " + keptLoader + " already there, so it may not load.";
                return m.Name + " " + m.Tag + (old == null ? " installed. Loads next start." : wasOff ? " updated (still off)." : " updated. Loads next start.") + note;
            }
            finally { try { Directory.Delete(work, true); } catch (Exception) { } }
        }

        static bool IsDoc(string rel)
        {
            return !rel.Contains("\\") && Regex.IsMatch(rel, @"^(readme|licen[cs]e|copying|changelog|changes|notice|credits)([._-].*)?$|\.(md|txt|pdf|html?)$", RegexOptions.IgnoreCase);
        }

        void ModInstall(FeedMod m, InstalledMod old)
        {
            if (modBusy) return;
            if (Process.GetProcessesByName("victyx-engine").Length > 0) { ModSay("Close the game first.", true); return; }
            modBusy = true;
            ModSay((old == null ? "Installing " : "Updating ") + m.Name + "…", false);
            BrowseShow();
            string done = "";
            ModWork(() =>
            {
                done = ModInstallWork(m, old);
            }, trouble =>
            {
                modBusy = false;
                if (trouble != "") ModSay(trouble, true); else ModSay(done ?? "", false);
                BrowseShow(); ModsShow();
            });
        }

        // Files another installed mod also lists (shared ones), which stay where they are.
        HashSet<string> SharedWith(InstalledMod i)
        {
            return new HashSet<string>(InstalledMods().Where(x => x.Id != i.Id).SelectMany(x => x.Files), StringComparer.OrdinalIgnoreCase);
        }
        List<string> Switchable(InstalledMod i)
        {
            var shared = SharedWith(i);
            return i.Files.Where(f => OffPath(f) != null && !shared.Contains(f)).ToList();
        }

        // On when any file it can switch off is in place (or it has none).
        bool ModOn(InstalledMod i)
        {
            var at = GameRoot();
            var can = Switchable(i);
            return can.Count == 0 || can.Any(f => File.Exists(System.IO.Path.Combine(at, f)));
        }
        bool ModSwitches(InstalledMod i) { return Switchable(i).Count > 0; }

        void ModFilesDelete(InstalledMod i)
        {
            var at = GameRoot();
            var shared = SharedWith(i);
            foreach (var rel in i.Files)
            {
                if (rel.Split('\\').Contains("..") || System.IO.Path.IsPathRooted(rel) || shared.Contains(rel)) continue;
                foreach (var one in new[] { rel, OffPath(rel) }.Where(x => x != null))
                {
                    var full = System.IO.Path.Combine(at, one);
                    if (File.Exists(full)) File.Delete(full);
                    // (Folders it brought, once empty; never VIctyx's own top folders.)
                    var sub = System.IO.Path.GetDirectoryName(one);
                    while (!string.IsNullOrEmpty(sub) && !Regex.IsMatch(sub, @"^(mods|bin|apps|mods\\off|bin\\plugins|bin\\scripts|bin\\mods)$", RegexOptions.IgnoreCase))
                    {
                        var d = System.IO.Path.Combine(at, sub);
                        if (Directory.Exists(d) && !Directory.EnumerateFileSystemEntries(d).Any()) Directory.Delete(d);
                        sub = System.IO.Path.GetDirectoryName(sub);
                    }
                }
            }
        }

        void ModTurn(InstalledMod i, bool on)
        {
            if (Process.GetProcessesByName("victyx-engine").Length > 0) { ModSay("Close the game first.", true); return; }
            var at = GameRoot();
            try
            {
                foreach (var f in Switchable(i))
                {
                    var from = System.IO.Path.Combine(at, on ? OffPath(f) : f);
                    var to = System.IO.Path.Combine(at, on ? f : OffPath(f));
                    if (!File.Exists(from)) continue;
                    if (File.Exists(to)) throw new IOException("a file of that name is already there (" + to + ")");
                    Directory.CreateDirectory(System.IO.Path.GetDirectoryName(to));
                    File.Move(from, to);
                }
                ModSay(i.Name + (on ? " on" : " off") + " from next start.", false);
            }
            catch (Exception e) { ModSay(i.Name + " was not switched: " + ModWrong(e), true); }
            BrowseShow(); ModsShow();
        }

        void ModOpen(InstalledMod i)
        {
            var exe = System.IO.Path.Combine(GameRoot(), i.Run);
            if (i.Run == "" || !File.Exists(exe)) { ModSay(i.Name + " is missing. Install it again.", true); return; }
            try { Process.Start(new ProcessStartInfo(exe) { WorkingDirectory = System.IO.Path.GetDirectoryName(exe), UseShellExecute = true }); }
            catch (Exception e) { ModSay(i.Name + " didn't open: " + e.Message, true); }
        }

        void ModRemove(InstalledMod i)
        {
            if (modBusy) return;
            if (Process.GetProcessesByName("victyx-engine").Length > 0) { ModSay("Close the game first.", true); return; }
            if (MessageBox.Show(window, "Remove " + i.Name + "?" + (i.Uninstall != "" ? "\n\nIts own uninstaller opens." : ""), "VIctyx", MessageBoxButton.YesNo, MessageBoxImage.Question) != MessageBoxResult.Yes) return;
            modBusy = true;
            BrowseShow();
            ModWork(() => ModRemoveWork(i), trouble =>
            {
                modBusy = false;
                if (trouble != "") ModSay(i.Name + " not fully removed: " + trouble, true); else ModSay(i.Name + " removed.", false);
                BrowseShow(); ModsShow();
            });
        }

        void ModRemoveWork(InstalledMod i)
        {
            if (i.Uninstall != "")
            {
                // (An uninstall command is a program and its arguments: "C:\...\unins000.exe" /x, or MsiExec.exe /X{...}.)
                var m = Regex.Match(i.Uninstall.Trim(), "^\"([^\"]+)\"\\s*(.*)$|^(\\S+)\\s*(.*)$");
                var exe = m.Groups[1].Success ? m.Groups[1].Value : m.Groups[3].Value;
                var args = m.Groups[1].Success ? m.Groups[2].Value : m.Groups[4].Value;
                using (var p = Process.Start(new ProcessStartInfo(exe, args) { UseShellExecute = true })) { if (p != null) p.WaitForExit(); }
            }
            ModFilesDelete(i);
            var all = InstalledMods();
            all.RemoveAll(x => x.Id == i.Id);
            InstalledSave(all);
        }

        // (--mod-check: the steps in turn, without asking or a window; each step's outcome and the mods folder
        // afterwards go to `said`.)
        int ModCheck(string steps, string said)
        {
            var lines = new List<string>();
            feed = ParseFeed(File.ReadAllText(opts["mods-feed"]));
            lines.Add("feed: " + feed.Count + " mods, " + feed.Count(m => m.OnOurEngine) + " on " + OurEngine);
            foreach (var step in steps.Split(';'))
            {
                var p = step.Split(':');
                var m = feed.FirstOrDefault(x => x.Id == p[0]);
                var mine = InstalledMods().FirstOrDefault(x => x.Id == p[0]);
                string outcome;
                try
                {
                    if (p[1] == "tag") { m.Tag = p[2]; outcome = "listed tag now " + p[2]; }
                    else if (p[1] == "install" || p[1] == "update") outcome = ModInstallWork(m, p[1] == "update" ? mine : null) ?? "declined";
                    else if (p[1] == "off" || p[1] == "on") { ModTurn(mine, p[1] == "on"); outcome = Find<TextBlock>("Note").Text; }
                    else if (p[1] == "remove") { ModRemoveWork(mine); outcome = "removed"; }
                    else outcome = "unknown step";
                }
                catch (Exception e) { outcome = "trouble: " + ModWrong(e); }
                lines.Add(step + " -> " + outcome);
                var files = new List<string>();
                foreach (var sub in new[] { "mods", BinRel() + "\\plugins", BinRel() + "\\scripts", "apps", BinRel() + "\\xinput1_4.dll" })
                {
                    var dir = System.IO.Path.Combine(GameRoot(), sub);
                    if (File.Exists(dir)) files.Add(sub);
                    if (Directory.Exists(dir)) files.AddRange(Directory.GetFiles(dir, "*", SearchOption.AllDirectories).Select(f => f.Substring(GameRoot().TrimEnd('\\').Length + 1)));
                }
                lines.Add("   folder: " + string.Join(", ", files.OrderBy(f => f)));
                var rec = InstalledMods().FirstOrDefault(x => x.Id == p[0]);
                if (rec != null) lines.Add("   record: " + rec.Kind + (rec.Run != "" ? " run=" + rec.Run : "") + (rec.Uninstall != "" ? " uninstall=" + rec.Uninstall : "") + " files=" + rec.Files.Count);
            }
            File.WriteAllLines(said, lines);
            return 0;
        }

        // The installed mod a file of the mods folder came with, for the Mods tab ("" when none).
        // The Get mods record a file of the mods folder came with, or null.
        InstalledMod ModRecord(ModFile f)
        {
            var at = GameRoot().TrimEnd('\\') + "\\";
            if (!f.Path.StartsWith(at, StringComparison.OrdinalIgnoreCase)) return null;
            var rel = f.Path.Substring(at.Length);
            return InstalledMods().FirstOrDefault(x => x.Files.Any(r => string.Equals(r, rel, StringComparison.OrdinalIgnoreCase) || string.Equals(OffPath(r), rel, StringComparison.OrdinalIgnoreCase)));
        }
    }
}
