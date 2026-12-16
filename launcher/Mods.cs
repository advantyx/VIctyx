// VIctyx launcher: the Mods tab. The game loads every .dll and .asi in three folders when it starts (VIctyx's own
// mods folder, the bin folder's, and one under the player's local app data), each file name once, the first folder
// first. Here they are listed with a switch each: off moves a file into an "off" folder inside its own, which the
// game does not look in, and on moves it back. Nothing here reads or changes what a mod does.

using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.IO;
using System.Linq;
using System.Windows;
using System.Windows.Controls;
using Microsoft.Win32;

namespace VIctyx
{
    class ModFile
    {
        public string Path, Name, Folder;
        public bool On;
        public long Bytes;
        public DateTime Changed;
        // (Why it does not load, where it would not: "" when it does.)
        public string Not = "";
    }

    partial class Launcher
    {
        StackPanel modList;

        // The folders the game loads mods from, in its order, each with the words for it.
        List<KeyValuePair<string, string>> ModFolders()
        {
            var parent = System.IO.Path.GetDirectoryName(binDir) ?? root;
            var all = new List<KeyValuePair<string, string>>
            {
                new KeyValuePair<string, string>(System.IO.Path.Combine(parent, "mods"), "mods"),
                new KeyValuePair<string, string>(System.IO.Path.Combine(binDir, "mods"), "bin\\mods"),
                new KeyValuePair<string, string>(System.IO.Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData), @"victyx\mods"), "AppData mods"),
            };
            return all.GroupBy(f => System.IO.Path.GetFullPath(f.Key).ToLowerInvariant()).Select(g => g.First()).ToList();
        }

        // Plugin hosts that load the .asi files beside them themselves (the engine leaves those to them).
        static readonly string[] AsiHosts = { "vicehook.dll" };

        internal static bool IsModFile(string file)
        {
            var ext = System.IO.Path.GetExtension(file).ToLowerInvariant();
            return ext == ".dll" || ext == ".asi";
        }

        List<ModFile> Mods()
        {
            var found = new List<ModFile>();
            var loads = new Dictionary<string, string>(StringComparer.OrdinalIgnoreCase);
            foreach (var folder in ModFolders())
            {
                var here = new List<ModFile>();
                foreach (var on in new[] { true, false })
                {
                    var dir = on ? folder.Key : System.IO.Path.Combine(folder.Key, "off");
                    if (!Directory.Exists(dir)) continue;
                    try
                    {
                        foreach (var f in new DirectoryInfo(dir).GetFiles().Where(f => IsModFile(f.Name)).OrderBy(f => f.Name, StringComparer.OrdinalIgnoreCase))
                            here.Add(new ModFile { Path = f.FullName, Name = f.Name, Folder = folder.Value, On = on, Bytes = f.Length, Changed = f.LastWriteTime });
                    }
                    catch (Exception) { }
                }
                var host = here.FirstOrDefault(m => m.On && AsiHosts.Contains(m.Name.ToLowerInvariant()));
                foreach (var m in here.Where(m => m.On))
                {
                    string first;
                    if (loads.TryGetValue(m.Name, out first)) m.Not = "Not loaded: same name in " + first + ".";
                    else
                    {
                        loads[m.Name] = m.Folder;
                        if (host != null && host != m && m.Name.EndsWith(".asi", StringComparison.OrdinalIgnoreCase)) m.Not = "Loaded by " + System.IO.Path.GetFileNameWithoutExtension(host.Name) + ".";
                    }
                }
                found.AddRange(here);
            }
            return found;
        }

        static string Size(long bytes)
        {
            if (bytes >= 1L << 30) return (bytes / (double)(1L << 30)).ToString("0.0", Inv) + " GB";
            if (bytes >= 1L << 20) return (bytes / (double)(1L << 20)).ToString("0.0", Inv) + " MB";
            return Math.Max(1, (bytes + 1023) / 1024).ToString(Inv) + " KB";
        }

        void ModsPage()
        {
            Page("Mods");
            var sec = Section(null);
            Option(sec, "NoMods", "Start without mods", "Check whether a mod causes a problem.", null);
            var buttons = new StackPanel { Orientation = Orientation.Horizontal };
            var add = new Button { Style = (Style)window.FindResource("Ghost"), Content = "Add a mod", Height = 30, Margin = new Thickness(0, 0, 8, 0) };
            add.Click += delegate { AddMods(); };
            var open = new Button { Style = (Style)window.FindResource("Ghost"), Content = "Open folder", Height = 30 };
            open.Click += delegate
            {
                var dir = ModFolders()[0].Key;
                try { Directory.CreateDirectory(dir); Process.Start(new ProcessStartInfo { FileName = dir, UseShellExecute = true }); } catch (Exception) { }
            };
            buttons.Children.Add(add); buttons.Children.Add(open);
            Option(sec, null, "Your mods", "Mods run with full access. Only add files you trust.", buttons);
            modList = Section("Installed");
            tabs["Mods"].Checked += delegate { ModsShow(); };
            ModsShow();
        }

        void ModsShow()
        {
            if (modList == null) return;
            modList.Children.Clear();
            var all = Mods();
            if (all.Count == 0)
            {
                var none = Text("No mods installed.", 12, "Dim", false);
                none.Margin = new Thickness(0, 10, 0, 10);
                modList.Children.Add(none);
                return;
            }
            foreach (var one in all)
            {
                var m = one;
                var sw = new CheckBox { Style = (Style)window.FindResource("Switch"), IsChecked = m.On, VerticalAlignment = VerticalAlignment.Center };
                var rec = ModRecord(m);
                var file = System.IO.Path.GetFileNameWithoutExtension(m.Name);
                var facts = Facts();
                if (!m.On) Fact(facts, "Off", "Danger", true);
                else if (m.Not != "") Fact(facts, m.Not, "Warn", false);
                if (rec != null && rec.Tag != "") Fact(facts, rec.Tag, "Faint", false);
                Fact(facts, Size(m.Bytes), "Faint", false);
                if (m.Folder != "mods") Fact(facts, m.Folder, "Faint", false);
                var name = rec != null ? rec.Name : file;
                var lead = rec == null ? null : rec.Repo + (string.Equals(file, rec.Name, StringComparison.OrdinalIgnoreCase) ? "" : "  \u00B7  " + m.Name);
                ModRow(modList, ModIcon(name, rec != null ? rec.Icon : null), name, lead, facts, sw);
                sw.Click += delegate { ModSwitch(m, sw.IsChecked == true); };
            }
        }

        void ModSwitch(ModFile m, bool on)
        {
            var dir = System.IO.Path.GetDirectoryName(m.Path);
            var to = on ? System.IO.Path.GetDirectoryName(dir) : System.IO.Path.Combine(dir, "off");
            var note = Find<TextBlock>("Note");
            try
            {
                Directory.CreateDirectory(to);
                var dest = System.IO.Path.Combine(to, m.Name);
                if (File.Exists(dest)) throw new IOException("a file of that name is already there (" + dest + ")");
                File.Move(m.Path, dest);
                note.Text = System.IO.Path.GetFileNameWithoutExtension(m.Name) + (on ? " is on from the next start." : " is off from the next start.");
                note.Foreground = B("Faint");
            }
            catch (Exception e)
            {
                note.Text = System.IO.Path.GetFileNameWithoutExtension(m.Name) + " was not moved" + (Process.GetProcessesByName("victyx-engine").Length > 0 ? " (close the game first)" : "") + ": " + e.Message;
                note.Foreground = B("Warn");
            }
            note.ToolTip = note.Text;
            ModsShow();
        }

        void AddMods()
        {
            var ask = new OpenFileDialog { Filter = "Mods (*.dll, *.asi)|*.dll;*.asi", Multiselect = true, Title = "Mods to add" };
            if (ask.ShowDialog(window) != true) return;
            var dir = ModFolders()[0].Key;
            var note = Find<TextBlock>("Note");
            var added = new List<string>();
            try
            {
                Directory.CreateDirectory(dir);
                foreach (var file in ask.FileNames.Where(IsModFile))
                {
                    var dest = System.IO.Path.Combine(dir, System.IO.Path.GetFileName(file));
                    if (string.Equals(System.IO.Path.GetFullPath(file), System.IO.Path.GetFullPath(dest), StringComparison.OrdinalIgnoreCase)) continue;
                    var off = System.IO.Path.Combine(dir, "off", System.IO.Path.GetFileName(file));
                    var there = File.Exists(dest) ? dest : File.Exists(off) ? off : null;
                    if (there != null && MessageBox.Show(window, System.IO.Path.GetFileName(file) + " is already in the mods folder" + (there == off ? ", turned off" : "") + ". Put the new one in its place?", "VIctyx", MessageBoxButton.YesNo, MessageBoxImage.Question) != MessageBoxResult.Yes) continue;
                    // Copied whole beside it first: a copy cut short never takes the place of a mod.
                    var temp = (there ?? dest) + ".part";
                    File.Copy(file, temp, true);
                    if (there != null) File.Delete(there);
                    File.Move(temp, there ?? dest);
                    added.Add(System.IO.Path.GetFileNameWithoutExtension(file));
                }
                note.Text = added.Count == 0 ? "No mod added." : "Added " + string.Join(", ", added) + ". Loads next start.";
                note.Foreground = B("Faint");
            }
            catch (Exception e) { note.Text = (added.Count > 0 ? "Added " + string.Join(", ", added) + ". " : "") + "Not added: " + e.Message; note.Foreground = B("Warn"); }
            note.ToolTip = note.Text;
            ModsShow();
        }

        // Mods that load at the next start (for the checks before it and the report).
        List<ModFile> ModsOn()
        {
            if (On("NoMods")) return new List<ModFile>();
            try { return Mods().Where(m => m.On && m.Not == "").ToList(); } catch (Exception) { return new List<ModFile>(); }
        }
    }
}
