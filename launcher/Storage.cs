// VIctyx launcher, the Files tab's storage and save checkpoints.
//
// Storage: what VIctyx's folders take on the drive, read when the tab opens, each with a button to clear what can
// be made again (the prepared shaders, logs, the benchmark's copy of the saves, update downloads). The graphics
// driver's own shader cache is shown, never cleared: the driver keeps it.
//
// Save checkpoints: the saves in one zip (data\checkpoints, the newest 10), made before every update and when the
// player asks, and put back on a click (the saves of the moment kept in a checkpoint first).

using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.IO;
using System.IO.Compression;
using System.Linq;
using System.Threading;
using System.Windows;
using System.Windows.Controls;

namespace VIctyx
{
    partial class Launcher
    {
        StackPanel storageList, checkpointList;

        // --- Storage -------------------------------------------------------------------------------------------
        static long FolderBytes(string dir, Func<FileInfo, bool> only = null)
        {
            long sum = 0;
            try
            {
                var d = new DirectoryInfo(dir);
                if (!d.Exists) return 0;
                foreach (var f in d.EnumerateFiles("*", SearchOption.AllDirectories))
                    try { if (only == null || only(f)) sum += f.Length; } catch (Exception) { }
            }
            catch (Exception) { }
            return sum;
        }

        // A log file a clear takes: not the session records, not the marks of the last start.
        static bool OldLog(FileInfo f)
        {
            return f.Directory.Name != "sessions" && f.Name != "session.json" && f.Name != "started.txt";
        }

        class Stored { public string Title, Text, Dir; public Func<FileInfo, bool> Only; public bool Clear; public string Warning; }

        List<Stored> StoredParts()
        {
            var data = DataDir();
            var local = Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData);
            return new List<Stored>
            {
                new Stored { Title = "Prepared shaders", Text = "Made again at the next start, which takes long (often 15 minutes or more).", Dir = System.IO.Path.Combine(data, "cache"), Clear = true,
                    Warning = "Clear the prepared shaders? The next start prepares every shader again, which can take well over 15 minutes. Only worth it when told to, or to free space." },
                new Stored { Title = "Saves and the game's settings", Text = "Never cleared here.", Dir = System.IO.Path.Combine(data, "data") },
                new Stored { Title = "Save checkpoints", Text = "Below. The newest 10 are kept.", Dir = System.IO.Path.Combine(data, "checkpoints") },
                new Stored { Title = "Logs", Text = "The session records are kept.", Dir = System.IO.Path.Combine(data, "logs"), Only = OldLog, Clear = true },
                new Stored { Title = "The benchmark's copy of the saves", Text = "Made again at the next benchmark or tune.", Dir = System.IO.Path.Combine(data, "benchmark"), Clear = true },
                new Stored { Title = "Update downloads", Text = "Left from the last update.", Dir = System.IO.Path.Combine(root, ".update"), Clear = true },
                new Stored { Title = "AMD's shader cache", Text = "The graphics driver's own: it keeps it, and Windows' Disk Cleanup can clear it.", Dir = System.IO.Path.Combine(local, @"AMD\DxcCache") },
                new Stored { Title = "NVIDIA's shader cache", Text = "The graphics driver's own: it keeps it, and Windows' Disk Cleanup can clear it.", Dir = System.IO.Path.Combine(local, @"NVIDIA\DXCache") },
            };
        }

        void StoragePart()
        {
            storageList = Section("Storage");
            CheckpointsPart();
            tabs["Files"].Checked += delegate { StorageShow(); CheckpointsShow(); };
        }

        void StorageShow()
        {
            storageList.Children.Clear();
            var drives = new List<string>();
            foreach (var path in new[] { GameDir(), DataDir(), Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData) })
            {
                if (path == "") continue;
                string letter;
                try { letter = System.IO.Path.GetPathRoot(System.IO.Path.GetFullPath(path)).TrimEnd('\\'); } catch (Exception) { continue; }
                var free = FreeGb(path);
                var line = letter + " " + (free >= 0 ? free + " GB free" : "free space unknown");
                if (!drives.Contains(line)) drives.Add(line);
            }
            Option(storageList, null, "Drives", string.Join("  ·  ", drives) + " (the game's, the data folder's, and Windows').", null);
            foreach (var one in StoredParts())
            {
                var part = one;
                if (!part.Clear && !Directory.Exists(part.Dir)) continue;
                FrameworkElement control = null;
                Button clear = null;
                if (part.Clear)
                {
                    clear = new Button { Style = (Style)window.FindResource("Ghost"), Content = "Clear", Height = 30, MinWidth = 80, IsEnabled = false };
                    control = clear;
                }
                var row = Option(storageList, null, part.Title, "Measuring…", control);
                var said = (TextBlock)((StackPanel)row.Children[0]).Children[1];
                ThreadPool.QueueUserWorkItem(delegate
                {
                    var bytes = FolderBytes(part.Dir, part.Only);
                    window.Dispatcher.BeginInvoke((Action)delegate
                    {
                        said.Text = (bytes == 0 ? "Empty" : Size(bytes)) + ". " + part.Text;
                        if (clear != null) clear.IsEnabled = bytes > 0;
                    });
                });
                if (clear != null) clear.Click += delegate { Clear(part); };
            }
        }

        void Clear(Stored part)
        {
            var note = Find<TextBlock>("Note");
            if (Process.GetProcessesByName("victyx-engine").Length > 0) { note.Text = "Close the game first."; note.Foreground = B("Warn"); return; }
            var ask = part.Warning ?? "Clear " + part.Title.ToLowerInvariant() + "?";
            if (MessageBox.Show(window, ask, "VIctyx", MessageBoxButton.YesNo, MessageBoxImage.Question) != MessageBoxResult.Yes) return;
            int failed = 0;
            try
            {
                var d = new DirectoryInfo(part.Dir);
                if (d.Exists)
                {
                    foreach (var f in FilesBelow(d).ToList())
                        if (part.Only == null || part.Only(f))
                            try { f.Attributes = FileAttributes.Normal; f.Delete(); } catch (Exception) { failed++; }
                    // (Folders left empty go too, the deepest first.)
                    foreach (var sub in DirsBelow(d).OrderByDescending(x => x.FullName.Length).ToList())
                        try { if (!sub.EnumerateFileSystemInfos().Any()) sub.Delete(); } catch (Exception) { }
                }
                note.Text = part.Title + (failed == 0 ? " cleared." : " cleared, but " + failed + " files were in use and stay.");
                note.Foreground = B(failed == 0 ? "Faint" : "Warn");
            }
            catch (Exception e) { note.Text = part.Title + " were not cleared: " + e.Message; note.Foreground = B("Warn"); }
            note.ToolTip = note.Text;
            StorageShow();
            Update();
        }

        // --- Save checkpoints ----------------------------------------------------------------------------------
        const int CheckpointsKept = 10;
        static readonly string[] SaveParts = { "saves", "storage" };

        string TitleDir() { return System.IO.Path.Combine(DataDir(), @"data\7952987A"); }
        string CheckpointDir() { return System.IO.Path.Combine(DataDir(), "checkpoints"); }

        // Files below `d`, not through junctions or links (a folder moved elsewhere by one keeps its files).
        static IEnumerable<FileInfo> FilesBelow(DirectoryInfo d)
        {
            var dirs = new Stack<DirectoryInfo>();
            dirs.Push(d);
            while (dirs.Count > 0)
            {
                var one = dirs.Pop();
                foreach (var f in one.GetFiles())
                    if ((f.Attributes & FileAttributes.ReparsePoint) == 0) yield return f;
                foreach (var sub in one.GetDirectories())
                    if ((sub.Attributes & FileAttributes.ReparsePoint) == 0) dirs.Push(sub);
            }
        }

        // Folders below `d` (not `d`), not through junctions or links.
        static IEnumerable<DirectoryInfo> DirsBelow(DirectoryInfo d)
        {
            var dirs = new Stack<DirectoryInfo>();
            dirs.Push(d);
            while (dirs.Count > 0)
                foreach (var sub in dirs.Pop().GetDirectories())
                    if ((sub.Attributes & FileAttributes.ReparsePoint) == 0) { dirs.Push(sub); yield return sub; }
        }

        // The saves in a zip named for now and `why`; the file, or null when there are no saves. All or nothing:
        // written to a .part file first, which goes on failure. Throws on failure. The newest CheckpointsKept stay,
        // and `keep` (a checkpoint about to be put back) whatever its age.
        string Checkpoint(string why, string keep = null)
        {
            var title = TitleDir();
            var files = SaveParts
                .Select(p => new DirectoryInfo(System.IO.Path.Combine(title, p)))
                .Where(d => d.Exists)
                .SelectMany(d => FilesBelow(d).Select(f => new { Part = d.Name, From = d, File = f }))
                .ToList();
            if (files.Count == 0) return null;
            var dir = CheckpointDir();
            Directory.CreateDirectory(dir);
            foreach (var stray in new DirectoryInfo(dir).GetFiles("*.part"))
                try { stray.Delete(); } catch (Exception) { }
            var safe = new string(why.Select(c => char.IsLetterOrDigit(c) || c == '.' ? c : '-').ToArray()).Trim('-');
            var stem = System.IO.Path.Combine(dir, "saves-" + DateTime.Now.ToString("yyyy-MM-dd-HHmmss", Inv) + (safe != "" ? "-" + safe : ""));
            var zip = stem + ".zip";
            for (var n = 2; File.Exists(zip); n++) zip = stem + "-" + n + ".zip";
            var temp = zip + ".part";
            try
            {
                using (var z = ZipFile.Open(temp, ZipArchiveMode.Create))
                    foreach (var one in files)
                    {
                        var name = one.Part + "/" + one.File.FullName.Substring(one.From.FullName.Length).TrimStart('\\').Replace('\\', '/');
                        var entry = z.CreateEntry(name, CompressionLevel.Optimal);
                        entry.LastWriteTime = one.File.LastWriteTime;
                        using (var src = new FileStream(one.File.FullName, FileMode.Open, FileAccess.Read, FileShare.ReadWrite | FileShare.Delete))
                        using (var dst = entry.Open()) src.CopyTo(dst);
                    }
                File.Move(temp, zip);
            }
            catch (Exception)
            {
                try { File.Delete(temp); } catch (Exception) { }
                throw;
            }
            var kept = keep == null ? null : System.IO.Path.GetFullPath(keep);
            foreach (var old in new DirectoryInfo(dir).GetFiles("saves-*.zip").OrderByDescending(f => f.LastWriteTimeUtc).Skip(CheckpointsKept))
                if (!string.Equals(old.FullName, kept, StringComparison.OrdinalIgnoreCase))
                    try { old.Delete(); } catch (Exception) { }
            return zip;
        }

        void CheckpointsPart()
        {
            var sec = Section("Save checkpoints");
            var make = new Button { Style = (Style)window.FindResource("Ghost"), Content = "Make one now", Height = 30, Margin = new Thickness(0, 0, 8, 0) };
            make.Click += delegate
            {
                var note = Find<TextBlock>("Note");
                if (Process.GetProcessesByName("victyx-engine").Length > 0) { note.Text = "Close the game first: it may be writing a save."; note.Foreground = B("Warn"); note.ToolTip = note.Text; return; }
                try { var made = Checkpoint("by-hand"); note.Text = made == null ? "There are no saves yet." : "Checkpoint made."; note.Foreground = B("Faint"); }
                catch (Exception e) { note.Text = "The checkpoint was not made: " + e.Message; note.Foreground = B("Warn"); }
                note.ToolTip = note.Text;
                CheckpointsShow();
            };
            var open = new Button { Style = (Style)window.FindResource("Ghost"), Content = "Open folder", Height = 30 };
            open.Click += delegate { try { Directory.CreateDirectory(CheckpointDir()); Process.Start(new ProcessStartInfo { FileName = CheckpointDir(), UseShellExecute = true }); } catch (Exception) { } };
            var both = new StackPanel { Orientation = Orientation.Horizontal };
            both.Children.Add(make); both.Children.Add(open);
            Option(sec, null, "Your saves, kept", "A checkpoint is made before every update, and when you press the button. Put back returns the saves of then; the saves of now are kept in a checkpoint first.", both);
            checkpointList = sec;
        }

        readonly List<UIElement> checkpointRows = new List<UIElement>();

        void CheckpointsShow()
        {
            foreach (var r in checkpointRows) checkpointList.Children.Remove(r);
            checkpointRows.Clear();
            var before = checkpointList.Children.Count;
            FileInfo[] all;
            try { var d = new DirectoryInfo(CheckpointDir()); all = d.Exists ? d.GetFiles("saves-*.zip").OrderByDescending(f => f.LastWriteTimeUtc).ToArray() : new FileInfo[0]; }
            catch (Exception) { all = new FileInfo[0]; }
            foreach (var one in all)
            {
                var f = one;
                var why = System.Text.RegularExpressions.Regex.Match(f.Name, @"^saves-\d{4}-\d\d-\d\d-\d{6}-?(.*?)(-\d+)?\.zip$").Groups[1].Value;
                var words = why == "by-hand" ? "made by hand" : why.StartsWith("before-") ? why.Replace('-', ' ') : why == "" ? "" : why.Replace('-', ' ');
                var back = new Button { Style = (Style)window.FindResource("Ghost"), Content = "Put back", Height = 30, MinWidth = 90 };
                back.Click += delegate { PutBack(f.FullName); };
                Option(checkpointList, null, f.LastWriteTime.ToString("ddd d MMM yyyy, HH:mm", Inv), Size(f.Length) + (words != "" ? ", " + words : "") + ".", back);
            }
            for (var i = before; i < checkpointList.Children.Count; i++) checkpointRows.Add(checkpointList.Children[i]);
        }

        void PutBack(string zip, bool ask = true)
        {
            var note = Find<TextBlock>("Note");
            if (Process.GetProcessesByName("victyx-engine").Length > 0) { note.Text = "Close the game first."; note.Foreground = B("Warn"); return; }
            if (ask && MessageBox.Show(window, "Put back the saves of " + File.GetLastWriteTime(zip).ToString("d MMM yyyy, HH:mm", Inv) + "? The saves of now are kept in a checkpoint first.", "VIctyx", MessageBoxButton.YesNo, MessageBoxImage.Question) != MessageBoxResult.Yes) return;
            var title = TitleDir();
            var fresh = title + ".putback";
            var old = title + ".before-putback";
            // Each move made, to undo in reverse: (from, to).
            var moved = new List<KeyValuePair<string, string>>();
            try
            {
                Checkpoint("before-put-back", zip);
                if (Directory.Exists(fresh)) Directory.Delete(fresh, true);
                ZipFile.ExtractToDirectory(zip, fresh);
                // Only the parts the checkpoint holds are put back; the others stay as they are.
                var parts = SaveParts.Where(p => Directory.Exists(System.IO.Path.Combine(fresh, p))).ToList();
                if (parts.Count == 0) throw new InvalidDataException("this checkpoint holds no saves.");
                Directory.CreateDirectory(title);
                if (Directory.Exists(old)) Directory.Delete(old, true);
                Directory.CreateDirectory(old);
                foreach (var part in parts)
                {
                    var now = System.IO.Path.Combine(title, part);
                    if (Directory.Exists(now)) { Directory.Move(now, System.IO.Path.Combine(old, part)); moved.Add(new KeyValuePair<string, string>(now, System.IO.Path.Combine(old, part))); }
                    Directory.Move(System.IO.Path.Combine(fresh, part), now);
                    moved.Add(new KeyValuePair<string, string>(System.IO.Path.Combine(fresh, part), now));
                }
            }
            catch (Exception e)
            {
                var undone = true;
                for (var i = moved.Count - 1; i >= 0; i--)
                    try { Directory.Move(moved[i].Value, moved[i].Key); } catch (Exception) { undone = false; }
                // (Once all is back, what was unpacked and the empty folder beside it go.)
                if (undone)
                    foreach (var d in new[] { fresh, old })
                        try { if (Directory.Exists(d) && (d == fresh || !Directory.EnumerateFileSystemEntries(d).Any())) Directory.Delete(d, true); } catch (Exception) { }
                note.Text = "The saves were not put back: " + e.Message + (undone ? " Your saves are as they were." : " Your saves of now are in the newest checkpoint; put that one back.");
                note.Foreground = B("Warn");
                note.ToolTip = note.Text;
                CheckpointsShow();
                return;
            }
            // Put back. What is left of the two folders goes; if it cannot, it only takes room.
            var left = false;
            foreach (var d in new[] { old, fresh })
                try { if (Directory.Exists(d)) Directory.Delete(d, true); } catch (Exception) { left = true; }
            note.Text = "Saves put back." + (left ? " A folder beside them could not be removed: " + old + "." : "");
            note.Foreground = B("Faint");
            note.ToolTip = note.Text;
            CheckpointsShow();
        }
    }
}
