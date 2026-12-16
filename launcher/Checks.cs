// VIctyx launcher: what is checked when Launch is pressed, before the game starts (known problems of this PC and
// these settings), and whether each preset fits this PC (a line under it where it likely does not).
//
// A check found is shown in the note and Launch becomes "Start anyway": a second press starts. Every check
// only reads; none changes the PC.

using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Runtime.InteropServices;
using System.Windows;
using System.Windows.Controls;
using Microsoft.Win32.SafeHandles;

namespace VIctyx
{
    partial class Launcher
    {
        // --- Memory --------------------------------------------------------------------------------------------
        [StructLayout(LayoutKind.Sequential)]
        struct MEMORYSTATUSEX
        {
            public uint dwLength, dwMemoryLoad;
            public ulong ullTotalPhys, ullAvailPhys, ullTotalPageFile, ullAvailPageFile, ullTotalVirtual, ullAvailVirtual, ullAvailExtendedVirtual;
        }
        [DllImport("kernel32.dll", SetLastError = true)] static extern bool GlobalMemoryStatusEx(ref MEMORYSTATUSEX m);

        // RAM free now, and the page file's size (what Windows can give programs beyond the RAM), in GB; -1
        // where unknown.
        void MemoryNow(out double free, out double page)
        {
            free = -1; page = -1;
            if (opts.ContainsKey("pretend"))
            {
                var p = opts["pretend"];
                var f = System.Text.RegularExpressions.Regex.Match(p, @"free=(\d+)");
                var c = System.Text.RegularExpressions.Regex.Match(p, @"page=(\d+)");
                if (f.Success) free = int.Parse(f.Groups[1].Value);
                if (c.Success) page = int.Parse(c.Groups[1].Value);
                return;
            }
            var m = new MEMORYSTATUSEX { dwLength = (uint)Marshal.SizeOf(typeof(MEMORYSTATUSEX)) };
            if (!GlobalMemoryStatusEx(ref m)) return;
            free = m.ullAvailPhys / 1073741824.0;
            page = Math.Max(0, ((double)m.ullTotalPageFile - m.ullTotalPhys) / 1073741824.0);
        }

        // --- Drives --------------------------------------------------------------------------------------------
        [DllImport("kernel32.dll", CharSet = CharSet.Unicode, SetLastError = true)]
        static extern SafeFileHandle CreateFile(string name, uint access, uint share, IntPtr security, uint creation, uint flags, IntPtr template);
        [DllImport("kernel32.dll", SetLastError = true)]
        static extern bool DeviceIoControl(SafeFileHandle device, uint code, byte[] input, int inputSize, byte[] output, int outputSize, out int returned, IntPtr overlapped);

        // Whether the drive of `path` is a spinning disk (Windows says it "incurs a seek penalty"); null where
        // Windows does not say (a network drive, a card reader). Needs no rights: the volume is opened for nothing.
        static bool? HardDisk(string path)
        {
            try
            {
                var letter = System.IO.Path.GetPathRoot(System.IO.Path.GetFullPath(path)).TrimEnd('\\');
                if (letter.Length != 2 || letter[1] != ':') return null;
                using (var h = CreateFile(@"\\.\" + letter, 0, 3, IntPtr.Zero, 3, 0, IntPtr.Zero))
                {
                    if (h.IsInvalid) return null;
                    // STORAGE_PROPERTY_QUERY { StorageDeviceSeekPenaltyProperty (7), PropertyStandardQuery (0) }.
                    var query = new byte[12];
                    BitConverter.GetBytes(7).CopyTo(query, 0);
                    var answer = new byte[12];
                    int got;
                    if (!DeviceIoControl(h, 0x2D1400, query, query.Length, answer, answer.Length, out got, IntPtr.Zero) || got < 9) return null;
                    return answer[8] != 0;
                }
            }
            catch (Exception) { return null; }
        }

        bool DriveIsHard(string path)
        {
            if (opts.ContainsKey("pretend")) return opts["pretend"].Contains("hdd=" + (path == DataDir() ? "data" : "game"));
            return HardDisk(path) == true;
        }

        static bool Writable(string dir)
        {
            try
            {
                Directory.CreateDirectory(dir);
                var probe = System.IO.Path.Combine(dir, ".victyx-write-check");
                File.WriteAllText(probe, "");
                File.Delete(probe);
                return true;
            }
            catch (Exception) { return false; }
        }

        // --- Fit -----------------------------------------------------------------------------------------------
        // Why a preset (its console profile and textures) likely does not fit this PC; "" when it fits or the PC
        // is not known. The same lines as the advice that picks the preset for this PC (Advise), whose preset
        // carries the "For this PC" mark.
        string FitOf(int console, int texture)
        {
            var aCard = (pc.Vram == 8 || pc.Vram == 11 || pc.Vram == 18 ? "an " : "a ") + pc.Vram + " GB card";
            if (console == 0 && pc.Vram > 0 && pc.Vram < 14) return "Likely too much for " + aCard + ".";
            if (console == 0 && pc.Ram > 0 && pc.Ram < 24) return "Likely too much for " + pc.Ram + " GB of RAM.";
            if (console == 1 && texture == 0 && pc.Vram > 0 && pc.Vram < 10) return "Likely too much for " + aCard + ".";
            if (pc.Vram > 0 && pc.Vram < 7) return "Cards under 8 GB will likely run out of memory.";
            return "";
        }

        // A line under each preset that likely does not fit this PC.
        void PresetFit()
        {
            foreach (var p in presets.Where(p => p.Set.ContainsKey("Console")))
            {
                var why = FitOf(p.Set["Console"], p.Set.ContainsKey("Texture") ? p.Set["Texture"] : 0);
                if (why == "") continue;
                var inner = presetButtons[p.Key].Content as StackPanel;
                if (inner == null) continue;
                var line = Text(why, 11.5, "Warn", false);
                line.Margin = new Thickness(0, 3, 0, 0);
                inner.Children.Add(line);
            }
        }

        // --- Before a start ------------------------------------------------------------------------------------
        // The known problems of this PC and these settings, in words for the note; none, nothing to say.
        internal List<string> KnownProblems()
        {
            var said = new List<string>();
            var data = DataDir();
            if (!Writable(data)) said.Add("The data folder cannot be written to (" + data + "): pick another under Files, outside Program Files.");
            if (TooOldCard()) said.Add("This card has no mesh shaders, which the game needs: it will likely not start.");
            var fit = FitOf(picks["Console"].SelectedIndex, picks["Texture"].SelectedIndex);
            if (fit != "") said.Add("These settings: " + fit.Substring(0, 1).ToLowerInvariant() + fit.Substring(1, fit.Length - 2) + ": the preset marked For this PC fits it.");
            var size = picks["Resolution"].SelectedIndex > 0 ? WindowSizes[picks["Resolution"].SelectedIndex].Split('x') : null;
            if (size != null && pc.Width > 0 && (int.Parse(size[0]) > pc.Width || int.Parse(size[1]) > pc.Height))
                said.Add("The window size is larger than your " + pc.Width + "x" + pc.Height + " screen: Automatic fits it.");
            double free, page;
            MemoryNow(out free, out page);
            if (free >= 0 && free < 6) said.Add("Only " + free.ToString("0.0", Inv) + " GB of RAM is free right now: close other programs first.");
            // (A page file Windows manages grows when needed; one that is off or set small does not.)
            if (page >= 0 && page < 4 && pc.Ram > 0 && pc.Ram < 48)
                said.Add("Windows' page file is " + (page < 0.5 ? "off" : "under 4 GB") + ", and with " + pc.Ram + " GB of RAM the game can close by itself when memory runs out: let Windows manage the page file size (System, About, Advanced system settings, Performance, Advanced, Virtual memory).");
            var game = GameDir();
            if (game != "" && DriveIsHard(game)) said.Add("The game is on a hard disk: loading the city from it can freeze the game for seconds. An SSD fits it far better.");
            else if (DriveIsHard(data)) said.Add("The data folder (shaders, saves) is on a hard disk: shaders load slowly from it. An SSD fits it far better.");
            var crashed = LastSessionCrashed();
            if (crashed) said.Add("The last session logged a crash or an error." + (ModsOn().Count > 0 ? " If it happens again, try Start without mods (Mods)." : "") + " Save report under Sessions puts what is needed in one zip.");
            return said;
        }

        // When the last start was (written at each start), or MinValue.
        DateTime LastStart()
        {
            try
            {
                var f = System.IO.Path.Combine(DataDir(), @"logs\started.txt");
                return File.Exists(f) ? File.GetLastWriteTimeUtc(f) : DateTime.MinValue;
            }
            catch (Exception) { return DateTime.MinValue; }
        }

        void MarkStart(string with)
        {
            try
            {
                var f = System.IO.Path.Combine(DataDir(), @"logs\started.txt");
                Directory.CreateDirectory(System.IO.Path.GetDirectoryName(f));
                File.WriteAllText(f, DateTime.Now.ToString("yyyy-MM-dd HH:mm", Inv) + Environment.NewLine + with + Environment.NewLine);
            }
            catch (Exception) { }
        }

        // Whether a crash log beside the title's settings was written after the last start.
        bool LastSessionCrashed()
        {
            if (opts.ContainsKey("pretend") && opts["pretend"].Contains("crashed")) return true;
            var since = LastStart();
            if (since == DateTime.MinValue) return false;
            try
            {
                var kept = new DirectoryInfo(System.IO.Path.Combine(DataDir(), "data"));
                return kept.Exists && kept.GetDirectories().SelectMany(d => d.GetFiles("crashes.log")).Any(f => f.LastWriteTimeUtc > since);
            }
            catch (Exception) { return false; }
        }

        // Launch pressed: the known problems first, once; the second press starts.
        string problemsShown;
        void LaunchPressed()
        {
            var found = KnownProblems();
            var key = string.Join("\n", found);
            if (found.Count > 0 && key != problemsShown)
            {
                problemsShown = key;
                var note = Find<TextBlock>("Note");
                note.Text = string.Join(" ", found);
                note.Foreground = B("Warn"); note.ToolTip = string.Join(Environment.NewLine, found);
                Find<Button>("GoButton").Content = "Start anyway";
                return;
            }
            problemsShown = null;
            Find<Button>("GoButton").Content = "Launch";
            if (UpscalerThere()) Launch();
        }
    }
}
