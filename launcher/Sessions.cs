// VIctyx launcher: the Sessions tab. The game writes a record of each session (VICTYX_SESSION_FILE: the frame rate
// of each part of it, what held the rate); a start writes over the last. Here each is kept when the launcher next
// opens (logs\sessions, the newest 30), with what it was started with and whether it logged a crash, and shown with
// its figures and the course of its frame rate. The tab also holds the report: the zip for a bug report, and a
// short summary to paste, both without the player's name and folders.

using System;
using System.Collections.Generic;
using System.Globalization;
using System.IO;
using System.Linq;
using System.Text;
using System.Text.RegularExpressions;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Media;
using System.Windows.Shapes;

namespace VIctyx
{
    class SessionKept
    {
        public string File;
        public DateTime Started;
        public double Seconds, Typical, Low;
        public string Held = "", With = "";
        public bool Crashed;
        public List<double> Course = new List<double>();
    }

    partial class Launcher
    {
        const int SessionsKept = 30;
        StackPanel sessionList;

        string SessionsDir() { return System.IO.Path.Combine(DataDir(), @"logs\sessions"); }

        static double JsonNumber(string json, string name)
        {
            var m = Regex.Match(json, "\"" + name + "\":" + @"\s*(-?\d+(?:\.\d+)?)");
            double v;
            return m.Success && double.TryParse(m.Groups[1].Value, NumberStyles.Float, CultureInfo.InvariantCulture, out v) ? v : 0;
        }

        // A kept record: the game's JSON, then (from the launcher) "with" and "crashed" lines after it.
        internal static SessionKept SessionRead(string file, string text)
        {
            var s = new SessionKept { File = file };
            var unix = JsonNumber(text, "started_unix");
            if (unix <= 0) return null;
            s.Started = new DateTime(1970, 1, 1, 0, 0, 0, DateTimeKind.Utc).AddSeconds(unix).ToLocalTime();
            s.Seconds = JsonNumber(text, "seconds"); s.Typical = JsonNumber(text, "typical_fps"); s.Low = JsonNumber(text, "slowest_tenth_fps");
            double card = JsonNumber(text, "card"), cap = JsonNumber(text, "cap"), processor = JsonNumber(text, "processor");
            var known = card + cap + processor;
            if (known >= s.Seconds / 2 && known > 0)
            {
                Func<double, string> share = v => " (" + Math.Round(100 * v / known).ToString("0", CultureInfo.InvariantCulture) + "% of the time)";
                if (card >= 0.6 * known) s.Held = "Bottleneck: GPU" + share(card);
                else if (processor >= 0.6 * known) s.Held = "Bottleneck: CPU" + share(processor);
                else if (cap >= 0.6 * known) s.Held = "Bottleneck: frame cap" + share(cap);
            }
            var course = Regex.Match(text, "\"fps_course\":" + @"\s*\[([^\]]*)\]");
            if (course.Success)
                foreach (var v in course.Groups[1].Value.Split(','))
                {
                    double d;
                    if (double.TryParse(v.Trim(), NumberStyles.Float, CultureInfo.InvariantCulture, out d)) s.Course.Add(d);
                }
            var with = Regex.Match(text, @"^with: (.*)$", RegexOptions.Multiline);
            if (with.Success) s.With = with.Groups[1].Value.Trim();
            s.Crashed = Regex.IsMatch(text, @"^crashed: yes", RegexOptions.Multiline);
            return s;
        }

        // The last session's record, kept (or kept again, if it grew since): once the launcher opens after it.
        void SessionsKeep()
        {
            try
            {
                var record = System.IO.Path.Combine(DataDir(), @"logs\session.json");
                if (!File.Exists(record)) return;
                var json = File.ReadAllText(record);
                var unix = JsonNumber(json, "started_unix");
                if (unix <= 0 || JsonNumber(json, "seconds") < 10) return;
                var dir = SessionsDir();
                Directory.CreateDirectory(dir);
                var kept = System.IO.Path.Combine(dir, "session-" + ((long)unix).ToString(CultureInfo.InvariantCulture) + ".json");
                if (File.Exists(kept) && File.GetLastWriteTimeUtc(kept) >= File.GetLastWriteTimeUtc(record)) return;
                var with = "";
                try
                {
                    var started = System.IO.Path.Combine(DataDir(), @"logs\started.txt");
                    if (File.Exists(started)) with = File.ReadAllLines(started).Skip(1).FirstOrDefault() ?? "";
                }
                catch (Exception) { }
                File.WriteAllText(kept, json.TrimEnd() + Environment.NewLine + "with: " + with + Environment.NewLine + "crashed: " + (LastSessionCrashed() ? "yes" : "no") + Environment.NewLine, new UTF8Encoding(false));
                foreach (var old in new DirectoryInfo(dir).GetFiles("session-*.json").OrderByDescending(f => f.Name).Skip(SessionsKept)) old.Delete();
            }
            catch (Exception) { }
        }

        List<SessionKept> Sessions()
        {
            var all = new List<SessionKept>();
            try
            {
                var dir = new DirectoryInfo(SessionsDir());
                if (!dir.Exists) return all;
                foreach (var f in dir.GetFiles("session-*.json"))
                {
                    try { var s = SessionRead(f.FullName, File.ReadAllText(f.FullName)); if (s != null) all.Add(s); } catch (Exception) { }
                }
            }
            catch (Exception) { }
            return all.OrderByDescending(s => s.Started).ToList();
        }

        // The course of a session's frame rate: a line across, its lowest and highest written beside it.
        FrameworkElement Course(SessionKept s)
        {
            var panel = new StackPanel { Orientation = Orientation.Horizontal, VerticalAlignment = VerticalAlignment.Center };
            if (s.Course.Count < 2) return panel;
            double w = 190, h = 34, lo = s.Course.Min(), hi = s.Course.Max();
            if (hi - lo < 1) { lo -= 0.5; hi += 0.5; }
            var line = new Polyline { Stroke = B("Accent"), StrokeThickness = 1.6, StrokeLineJoin = PenLineJoin.Round };
            for (int i = 0; i < s.Course.Count; i++)
                line.Points.Add(new Point(w * i / (s.Course.Count - 1), h - 2 - (h - 4) * (s.Course[i] - lo) / (hi - lo)));
            var canvas = new Canvas { Width = w, Height = h };
            canvas.Children.Add(line);
            panel.Children.Add(canvas);
            var range = new StackPanel { Margin = new Thickness(8, 0, 0, 0), VerticalAlignment = VerticalAlignment.Center };
            range.Children.Add(Text(hi.ToString("0", Inv), 10.5, "Faint", false));
            var low = Text(lo.ToString("0", Inv), 10.5, "Faint", false); low.Margin = new Thickness(0, 6, 0, 0);
            range.Children.Add(low);
            panel.Children.Add(range);
            return panel;
        }

        void SessionsPage()
        {
            Page("Sessions");
            var sec = Section(null);
            var save = new Button { Style = (Style)window.FindResource("Ghost"), Content = "Save report", Height = 30, Margin = new Thickness(0, 0, 8, 0) };
            save.Click += delegate { SaveReport(); };
            var copy = new Button { Style = (Style)window.FindResource("Ghost"), Content = "Copy summary", Height = 30 };
            copy.Click += delegate
            {
                var note = Find<TextBlock>("Note");
                try { Clipboard.SetText(Summary()); note.Text = "Summary copied: paste it with your bug report. Look through it first."; note.Foreground = B("Faint"); }
                catch (Exception e) { note.Text = "The summary was not copied: " + e.Message; note.Foreground = B("Warn"); }
                note.ToolTip = note.Text;
            };
            var both = new StackPanel { Orientation = Orientation.Horizontal };
            both.Children.Add(save); both.Children.Add(copy);
            Option(sec, null, "Report a problem", "Save report puts the logs, your settings, your PC's parts and the last sessions in one zip. Copy summary copies a few lines to paste in a chat. Your name and folders are taken out, and nothing is sent.", both);
            sessionList = Section("Your last sessions (the newest " + SessionsKept + " are kept)");
            tabs["Sessions"].Checked += delegate { SessionsShow(); };
        }

        void SessionsShow()
        {
            if (sessionList == null) return;
            sessionList.Children.Clear();
            var all = Sessions();
            if (all.Count == 0)
            {
                var none = Text("None yet. A session is listed here once the launcher opens after it.", 12, "Dim", false);
                none.Margin = new Thickness(0, 10, 0, 10);
                sessionList.Children.Add(none);
                return;
            }
            foreach (var s in all)
            {
                var title = s.Started.ToString("ddd d MMM, HH:mm", Inv) + "  ·  " + Ran(s.Seconds / 60);
                var lines = new List<string> { s.Typical.ToString("0", Inv) + " FPS median, " + s.Low.ToString("0", Inv) + " FPS 10% low." };
                if (s.Held != "") lines.Add(s.Held + ".");
                if (s.With != "") lines.Add("Started with " + s.With + ".");
                var row = Option(sessionList, null, title, string.Join(" ", lines), Course(s));
                if (s.Crashed)
                {
                    var warn = Text("Logged a crash or an error.", 12, "Warn", false);
                    warn.Margin = new Thickness(0, 2, 0, 0);
                    ((StackPanel)row.Children[0]).Children.Add(warn);
                }
            }
        }

        // What a bug report needs first, in a few lines: version, PC, settings, the last session, the last error.
        string Summary()
        {
            var lines = new List<string>
            {
                "VIctyx " + (own != null ? own.Name : "(built from source)"),
                "PC: " + pc.Card + " (" + pc.Vram + " GB), " + pc.Ram + " GB RAM, " + pc.Threads + " threads, " + pc.Width + "x" + pc.Height,
                "Windows build: " + Microsoft.Win32.Registry.GetValue(@"HKEY_LOCAL_MACHINE\SOFTWARE\Microsoft\Windows NT\CurrentVersion", "CurrentBuildNumber", "?"),
                "Preset: " + CurrentPreset() + ", " + Find<TextBlock>("Chip").Text.Replace("  ·  ", ", "),
            };
            var mods = ModsOn();
            lines.Add("Mods: " + (mods.Count == 0 ? (On("NoMods") ? "off" : "none") : string.Join(", ", mods.Select(m => m.Name))));
            var last = Sessions().FirstOrDefault();
            if (last != null)
                lines.Add("Last session: " + Ran(last.Seconds / 60) + ", " + last.Typical.ToString("0", Inv) + " FPS median, " + last.Low.ToString("0", Inv) + " FPS 10% low" + (last.Held != "" ? ", " + last.Held : "") + (last.Crashed ? ", logged a crash or an error" : ""));
            var known = KnownProblems();
            if (known.Count > 0) lines.Add("Checks: " + string.Join(" ", known));
            var file = System.IO.Path.Combine(DataDir(), @"logs\last-run.log");
            if (File.Exists(file)) { var was = logFile; logFile = file; lines.Add("Last log line: " + LastLine()); logFile = was; }
            return Cleaned(string.Join(Environment.NewLine, lines), PersonalNames().ToList());
        }
    }
}
