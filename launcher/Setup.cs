// VIctyx setup. The launcher with a release packed into it (tools\release\package.ps1) is VIctyx-Setup.exe and
// installs that release; the installed launcher removes it again (--uninstall 1).
//
// It writes only below the chosen folder, two shortcuts and its line in Windows' list of apps, and needs no
// Administrator rights. `bin\files.txt` lists what a release brought, with each file's SHA-256: an update and a
// removal take away those files and no others (a player's controls.ini, add-ons and saves stay).
//
// The launcher's Updates tab starts a copy of itself with --update <zip>: the same installing, from that archive.
//   --update <zip> --folder <folder>  --name <version>  --after <process id to wait for>
//
// Command line (for checks): --folder <folder>  --quiet 1 (no window)  --said <file> (the answer)
//                            --shortcuts 0 (neither shortcuts nor the line in Windows' list)
//                            --experimental 1 (experimental builds asked for; the switch of the window)
//                            --picture <png> --show <ready|working|done> (draws the window)

using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.IO;
using System.IO.Compression;
using System.Linq;
using System.Reflection;
using System.Runtime.InteropServices;
using System.Security.Cryptography;
using System.Text.RegularExpressions;
using System.Threading;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Markup;
using System.Windows.Shapes;
using Microsoft.Win32;
using Microsoft.Win32.SafeHandles;
using IOPath = System.IO.Path;

namespace VIctyx
{
    // What went wrong, in words for the window.
    class SetupTrouble : Exception { public SetupTrouble(string text) : base(text) { } }

    class Setup
    {
        const string Payload = "release.zip", ListFile = @"bin\files.txt", GameExe = "game_scarlett_master.exe";
        const string AppKey = @"Software\Microsoft\Windows\CurrentVersion\Uninstall\VIctyx";

        readonly Dictionary<string, string> opts = new Dictionary<string, string>();
        readonly bool removing, updating;
        Window window;
        bool busy, finished;
        string installed = "";

        // Whether this start is a setup's and not the launcher's.
        public static bool Asked(string[] args)
        {
            return args.Contains("--uninstall") || args.Contains("--update")
                || Assembly.GetExecutingAssembly().GetManifestResourceNames().Contains(Payload);
        }

        public Setup(string[] args)
        {
            for (int i = 0; i + 1 < args.Length; i += 2)
                if (args[i].StartsWith("--")) opts[args[i].Substring(2)] = args[i + 1];
            removing = opts.ContainsKey("uninstall");
            updating = opts.ContainsKey("update");
        }

        string Opt(string key) { string v; return opts.TryGetValue(key, out v) ? v : ""; }

        static string Version
        {
            get { return ((AssemblyInformationalVersionAttribute)Attribute.GetCustomAttribute(Assembly.GetExecutingAssembly(), typeof(AssemblyInformationalVersionAttribute))).InformationalVersion; }
        }

        public int Run(Application app)
        {
            if (removing && Opt("folder") == "") return Elsewhere();
            if (Opt("quiet") == "1")
            {
                var said = Try(() => { if (removing) Remove(Opt("folder")); else Install(Opt("folder"), true, Opt("experimental") == "1", x => { }); });
                if (Opt("said") != "") File.WriteAllText(Opt("said"), said == "" ? "done" : said);
                return said == "" ? 0 : 1;
            }
            Build();
            if (Opt("picture") != "") return Picture();
            return app.Run(window);
        }

        // --- The files ------------------------------------------------------------------------------------

        static string Root(string folder) { return IOPath.GetFullPath(folder.Trim()).TrimEnd('\\'); }

        // A path of the list below `root`; refused where it would lead out of it.
        static string Below(string root, string name)
        {
            var full = IOPath.GetFullPath(IOPath.Combine(root, name.Replace('/', '\\')));
            if (!full.StartsWith(root + "\\", StringComparison.OrdinalIgnoreCase)) throw new SetupTrouble("The release names a file outside its folder.");
            return full;
        }

        // The files a list names, with their SHA-256: "<64 hex>  <path>" a line.
        static Dictionary<string, string> Listed(string text)
        {
            var all = new Dictionary<string, string>(StringComparer.OrdinalIgnoreCase);
            foreach (Match m in Regex.Matches(text, @"^([0-9a-f]{64})  ([^\r\n]+?)\r?$", RegexOptions.Multiline)) all[m.Groups[2].Value] = m.Groups[1].Value;
            return all;
        }

        static bool IsOurs(string root)
        {
            return File.Exists(IOPath.Combine(root, ListFile)) || File.Exists(IOPath.Combine(root, @"bin\victyx-engine.exe"));
        }

        static bool Empty(string dir) { return !Directory.Exists(dir) || !Directory.EnumerateFileSystemEntries(dir).Any(); }

        // Where a chosen folder installs to: a folder with other things in it gets one of its own inside.
        static string Place(string chosen)
        {
            chosen = chosen.Trim();
            if (chosen == "") throw new SetupTrouble("Choose a folder.");
            string root;
            try { root = Root(chosen); } catch (Exception) { throw new SetupTrouble("That is not a folder Windows can make."); }
            if (!Regex.IsMatch(chosen, @"^[A-Za-z]:[\\/]")) throw new SetupTrouble("Choose a folder on one of this PC's drives.");
            var drive = root.Length == 2;
            for (var up = drive ? null : root; up != null; up = IOPath.GetDirectoryName(up))
                if (File.Exists(IOPath.Combine(up, GameExe))) throw new SetupTrouble("That is inside the game's folder. Choose another one.");
            if (drive || !IsOurs(root) && !Empty(root) && !IOPath.GetFileName(root).Equals("VIctyx", StringComparison.OrdinalIgnoreCase)) root += @"\VIctyx";
            foreach (var f in new[] { Environment.SpecialFolder.ProgramFiles, Environment.SpecialFolder.ProgramFilesX86, Environment.SpecialFolder.Windows })
            {
                var p = Environment.GetFolderPath(f);
                if (p != "" && (root + "\\").StartsWith(p + "\\", StringComparison.OrdinalIgnoreCase)) throw new SetupTrouble("Windows protects that folder, and VIctyx keeps its files beside itself. Choose another one.");
            }
            if (!IsOurs(root) && !Empty(root)) throw new SetupTrouble("That folder holds other files. Choose an empty one.");
            return root;
        }

        static void NothingRuns(string root)
        {
            if (Process.GetProcessesByName("victyx-engine").Length > 0) throw new SetupTrouble("Close the game first.");
            foreach (var p in Process.GetProcessesByName("VIctyx"))
                using (p)
                {
                    string exe = "";
                    try { exe = p.MainModule.FileName; } catch (Exception) { }
                    if (exe.Equals(IOPath.Combine(root, "VIctyx.exe"), StringComparison.OrdinalIgnoreCase)) throw new SetupTrouble("Close the VIctyx launcher first.");
                }
        }

        // Refuses before anything is taken away where another program holds one of the files.
        static void NothingHeld(string root)
        {
            var list = IOPath.Combine(root, ListFile);
            var names = File.Exists(list) ? Listed(File.ReadAllText(list)).Keys : (IEnumerable<string>)new[] { "VIctyx.exe", @"bin\victyx-engine.exe" };
            foreach (var path in names.Select(n => Below(root, n)).Where(File.Exists))
                try { using (File.Open(path, FileMode.Open, FileAccess.Read, FileShare.Delete)) { } }
                catch (IOException) { throw new SetupTrouble("Another program is using " + IOPath.GetFileName(path) + ". Close it and try again."); }
        }

        static void Delete(string path)
        {
            if (!File.Exists(path)) return;
            File.SetAttributes(path, FileAttributes.Normal);
            File.Delete(path);
        }

        static void DeleteEmpty(IEnumerable<string> dirs)
        {
            foreach (var d in dirs.OrderByDescending(d => d.Length))
                if (Directory.Exists(d) && Empty(d)) Directory.Delete(d);
        }

        // Takes away what the list of the release there names; files it does not name stay.
        // (A release that came with AMD's FSR files is followed by ones that do not: they stay, as the add-on they are now.)
        static void TakeAway(string root, bool updating)
        {
            var list = IOPath.Combine(root, ListFile);
            if (!File.Exists(list))
            {
                // A copy without a list: its shader folder must not outlive its engine.
                var shaders = IOPath.Combine(root, @"bin\shader-replace");
                if (Directory.Exists(shaders)) Directory.Delete(shaders, true);
                return;
            }
            var dirs = new HashSet<string>(StringComparer.OrdinalIgnoreCase);
            foreach (var name in Listed(File.ReadAllText(list)).Keys)
            {
                if (updating && name.StartsWith(@"bin\fsr\", StringComparison.OrdinalIgnoreCase)) continue;
                var path = Below(root, name);
                Delete(path);
                for (var up = IOPath.GetDirectoryName(path); up != null && up.Length > root.Length; up = IOPath.GetDirectoryName(up)) dirs.Add(up);
            }
            Delete(list);
            DeleteEmpty(dirs);
        }

        // The stable release in `root` as an archive like the one it came in, for the way back from an experimental build.
        // Nothing is kept where one of its files is not as it came: it could not be installed again.
        static void Keep(string root)
        {
            var card = ReleaseCard.In(root);
            var list = IOPath.Combine(root, ListFile);
            if (card == null || card.Experimental || !File.Exists(list)) return;
            var to = IOPath.Combine(root, @"bin\kept\stable.zip");
            Directory.CreateDirectory(IOPath.GetDirectoryName(to));
            Delete(to);
            try
            {
                using (var file = File.Create(to + ".part"))
                using (var zip = new ZipArchive(file, ZipArchiveMode.Create))
                {
                    foreach (var f in Listed(File.ReadAllText(list)))
                    {
                        var path = Below(root, f.Key);
                        using (var sha = SHA256.Create())
                        using (var from = File.OpenRead(path))
                            if (string.Concat(sha.ComputeHash(from).Select(b => b.ToString("x2"))) != f.Value) throw new InvalidDataException();
                        zip.CreateEntryFromFile(path, "VIctyx/" + f.Key.Replace('\\', '/'), CompressionLevel.Fastest);
                    }
                    zip.CreateEntryFromFile(list, "VIctyx/" + ListFile.Replace('\\', '/'));
                }
                File.Move(to + ".part", to);
            }
            catch (Exception) { try { Delete(to + ".part"); } catch (Exception) { } }
        }

        // The launcher that asked for this update closes first.
        void Await()
        {
            int id;
            if (!int.TryParse(Opt("after"), out id)) return;
            try { using (var p = Process.GetProcessById(id)) p.WaitForExit(30000); } catch (ArgumentException) { }
        }

        // The setup's answer to "Experimental builds", for the launcher's first start (Updates.cs, `VersionsFromSetup`).
        // Not in the release's list of files: an update leaves it, and the launcher deletes it once read.
        internal const string VersionsFile = @"bin\versions-from-setup.txt";

        static void Versions(string root, bool experimental)
        {
            File.WriteAllText(IOPath.Combine(root, VersionsFile), experimental ? "experimental" : "stable");
        }

        void Install(string chosen, bool desktop, bool experimental, Action<double> progress)
        {
            if (updating) Await();
            var root = Place(chosen);
            NothingRuns(root);
            using (var zip = new ZipArchive(updating ? File.OpenRead(Opt("update")) : Assembly.GetExecutingAssembly().GetManifestResourceStream(Payload), ZipArchiveMode.Read))
            {
                long size = zip.Entries.Sum(e => e.Length), had = 0;
                if (new DriveInfo(IOPath.GetPathRoot(root)).AvailableFreeSpace < size + (200L << 20)) throw new SetupTrouble("That drive is too full.");
                Directory.CreateDirectory(root);
                // Unpacked and checked in a folder of its own first: the old version stays whole until then.
                var part = IOPath.Combine(root, ".setup");
                if (Directory.Exists(part)) Directory.Delete(part, true);
                try
                {
                    string text = "";
                    var got = new Dictionary<string, string>(StringComparer.OrdinalIgnoreCase);
                    foreach (var e in zip.Entries)
                    {
                        // (The archive's files lie in a folder "VIctyx".)
                        var name = e.FullName.Substring(e.FullName.IndexOf('/') + 1).Replace('/', '\\');
                        if (name == "" || name.EndsWith("\\")) continue;
                        var to = Below(part, name);
                        Directory.CreateDirectory(IOPath.GetDirectoryName(to));
                        using (var sha = SHA256.Create())
                        using (var from = e.Open())
                        using (var file = File.Create(to))
                        {
                            var some = new byte[1 << 17];
                            int n;
                            while ((n = from.Read(some, 0, some.Length)) > 0)
                            {
                                file.Write(some, 0, n);
                                sha.TransformBlock(some, 0, n, null, 0);
                                had += n;
                                progress(0.95 * had / size);
                            }
                            sha.TransformFinalBlock(some, 0, 0);
                            got[name] = string.Concat(sha.Hash.Select(b => b.ToString("x2")));
                        }
                        if (name.Equals(ListFile, StringComparison.OrdinalIgnoreCase)) text = File.ReadAllText(to);
                    }
                    var listed = Listed(text);
                    if (listed.Count == 0 || listed.Any(f => !got.ContainsKey(f.Key) || got[f.Key] != f.Value)) throw new SetupTrouble("This setup file is damaged. Download it again.");
                    NothingRuns(root);
                    NothingHeld(root);
                    var coming = ReleaseCard.In(part);
                    if (coming != null && coming.Experimental) Keep(root);
                    TakeAway(root, true);
                    // (The list goes last: with it in place everything it names is.)
                    foreach (var name in got.Keys.OrderBy(n => n.Equals(ListFile, StringComparison.OrdinalIgnoreCase)))
                    {
                        var to = Below(root, name);
                        Directory.CreateDirectory(IOPath.GetDirectoryName(to));
                        Delete(to);
                        File.Move(IOPath.Combine(part, name), to);
                    }
                    var kept = IOPath.Combine(root, @"bin\kept");
                    if (!(coming != null && coming.Experimental) && Directory.Exists(kept)) Directory.Delete(kept, true);
                }
                finally
                {
                    try { if (Directory.Exists(part)) Directory.Delete(part, true); DeleteEmpty(new[] { root }); } catch (Exception) { }
                }
                // (An update changes no shortcuts, and a copy from the zip has no line in Windows' list.)
                if (updating) { if (Known().Equals(root, StringComparison.OrdinalIgnoreCase)) using (var k = Registry.CurrentUser.CreateSubKey(AppKey)) k.SetValue("DisplayVersion", (ReleaseCard.In(root) ?? new ReleaseCard { Name = Opt("name") }).Name); }
                else if (Opt("shortcuts") != "0") Register(root, size, desktop);
                if (!updating) Versions(root, experimental);
                installed = root;
                progress(1);
            }
        }

        void Remove(string folder)
        {
            var root = Root(folder);
            if (!File.Exists(IOPath.Combine(root, ListFile))) throw new SetupTrouble("No installed VIctyx was found in that folder.");
            NothingRuns(root);
            NothingHeld(root);
            TakeAway(root, false);
            Delete(IOPath.Combine(root, VersionsFile));
            // The add-ons the launcher fetched. (truekeys' files in the game folder are not touched.)
            foreach (var name in new[] { "dlss", "fsr", "xess", "truekeys", "kept" })
            {
                var d = IOPath.Combine(root, "bin", name);
                if (Directory.Exists(d)) Directory.Delete(d, true);
            }
            DeleteEmpty(new[] { IOPath.Combine(root, "bin"), root });
            if (Opt("shortcuts") != "0") Unregister(root);
        }

        // What an action ran into, in words; nothing where it went well.
        static string Try(Action what)
        {
            try { what(); return ""; }
            catch (SetupTrouble e) { return e.Message; }
            catch (UnauthorizedAccessException) { return "Windows did not allow writing there. Choose another folder, or close programs that use it."; }
            catch (InvalidDataException) { return "This setup file is damaged. Download it again."; }
            catch (IOException e) { return "The files could not be written: " + e.Message; }
            catch (Exception e) { return "It did not work: " + e.Message; }
        }

        // --- Windows: shortcuts and the list of apps ---------------------------------------------------------

        static string Shortcut(Environment.SpecialFolder where) { return IOPath.Combine(Environment.GetFolderPath(where), "VIctyx.lnk"); }

        // Windows' own shortcut object (IShellLinkW, its methods in the order Windows lists them).
        [ComImport, Guid("00021401-0000-0000-C000-000000000046")] class ShellLink { }
        [ComImport, Guid("000214F9-0000-0000-C000-000000000046"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
        interface IShellLink
        {
            void GetPath([Out, MarshalAs(UnmanagedType.LPWStr)] System.Text.StringBuilder file, int size, IntPtr found, uint flags);
            void GetIDList(out IntPtr list);
            void SetIDList(IntPtr list);
            void GetDescription([Out, MarshalAs(UnmanagedType.LPWStr)] System.Text.StringBuilder text, int size);
            void SetDescription([MarshalAs(UnmanagedType.LPWStr)] string text);
            void GetWorkingDirectory([Out, MarshalAs(UnmanagedType.LPWStr)] System.Text.StringBuilder dir, int size);
            void SetWorkingDirectory([MarshalAs(UnmanagedType.LPWStr)] string dir);
            void GetArguments([Out, MarshalAs(UnmanagedType.LPWStr)] System.Text.StringBuilder args, int size);
            void SetArguments([MarshalAs(UnmanagedType.LPWStr)] string args);
            void GetHotkey(out short key);
            void SetHotkey(short key);
            void GetShowCmd(out int how);
            void SetShowCmd(int how);
            void GetIconLocation([Out, MarshalAs(UnmanagedType.LPWStr)] System.Text.StringBuilder file, int size, out int index);
            void SetIconLocation([MarshalAs(UnmanagedType.LPWStr)] string file, int index);
            void SetRelativePath([MarshalAs(UnmanagedType.LPWStr)] string file, uint reserved);
            void Resolve(IntPtr window, uint flags);
            void SetPath([MarshalAs(UnmanagedType.LPWStr)] string file);
        }

        // The program the shortcut file `at` starts.
        static string LinkTarget(string at)
        {
            var link = new ShellLink();
            ((System.Runtime.InteropServices.ComTypes.IPersistFile)link).Load(at, 0);
            var to = new System.Text.StringBuilder(1024);
            ((IShellLink)link).GetPath(to, to.Capacity, IntPtr.Zero, 0);
            return to.ToString();
        }

        static void MakeLink(Environment.SpecialFolder where, string exe)
        {
            // (A folder a policy protects: the program is in place all the same.)
            try
            {
                var link = new ShellLink();
                ((IShellLink)link).SetPath(exe);
                ((IShellLink)link).SetWorkingDirectory(IOPath.GetDirectoryName(exe));
                ((System.Runtime.InteropServices.ComTypes.IPersistFile)link).Save(Shortcut(where), true);
            }
            catch (Exception) { }
        }

        static void Register(string root, long size, bool desktop)
        {
            var exe = IOPath.Combine(root, "VIctyx.exe");
            MakeLink(Environment.SpecialFolder.Programs, exe);
            if (desktop) MakeLink(Environment.SpecialFolder.DesktopDirectory, exe);
            using (var k = Registry.CurrentUser.CreateSubKey(AppKey))
            {
                k.SetValue("DisplayName", "VIctyx");
                k.SetValue("DisplayVersion", Version);
                k.SetValue("Publisher", "VIctyx");
                k.SetValue("DisplayIcon", exe);
                k.SetValue("InstallLocation", root);
                k.SetValue("UninstallString", "\"" + exe + "\" --uninstall 1");
                k.SetValue("EstimatedSize", (int)(size >> 10), RegistryValueKind.DWord);
                k.SetValue("NoModify", 1, RegistryValueKind.DWord);
                k.SetValue("NoRepair", 1, RegistryValueKind.DWord);
            }
        }

        static string Known()
        {
            using (var k = Registry.CurrentUser.OpenSubKey(AppKey)) return k == null ? "" : (string)k.GetValue("InstallLocation", "");
        }

        // (Only what leads to this copy: another one may be installed elsewhere.)
        static void Unregister(string root)
        {
            var exe = IOPath.Combine(root, "VIctyx.exe");
            foreach (var where in new[] { Environment.SpecialFolder.Programs, Environment.SpecialFolder.DesktopDirectory })
                try
                {
                    var at = Shortcut(where);
                    if (File.Exists(at) && exe.Equals(LinkTarget(at), StringComparison.OrdinalIgnoreCase)) File.Delete(at);
                }
                catch (Exception) { }
            if (Known().Equals(root, StringComparison.OrdinalIgnoreCase)) Registry.CurrentUser.DeleteSubKey(AppKey, false);
        }

        // A program cannot delete its own file: a copy of it in the temporary folder does the removing.
        static int Elsewhere()
        {
            var me = Assembly.GetExecutingAssembly().Location;
            var copy = IOPath.Combine(IOPath.GetTempPath(), "VIctyx-remove-" + Guid.NewGuid().ToString("N").Substring(0, 8) + ".exe");
            File.Copy(me, copy);
            Process.Start(new ProcessStartInfo { FileName = copy, Arguments = "--uninstall 1 --folder \"" + IOPath.GetDirectoryName(me) + "\"", WorkingDirectory = IOPath.GetTempPath(), UseShellExecute = false });
            return 0;
        }

        // --- The window -------------------------------------------------------------------------------------

        T Find<T>(string name) where T : class { return window.FindName(name) as T; }

        static Window Load(string name)
        {
            using (var s = Assembly.GetExecutingAssembly().GetManifestResourceStream(name)) return (Window)XamlReader.Load(s);
        }

        // Where it was installed before, else the drive with the most room: the prepared shaders beside the
        // program grow to tens of GB. A hard drive only where no other drive has 60 GB free: the game waits for
        // what is written beside the program.
        static string Suggested()
        {
            var known = Known();
            if (known != "" && IsOurs(known)) return known;
            var best = DriveInfo.GetDrives().Where(d => { try { return d.DriveType == DriveType.Fixed && d.IsReady && d.DriveFormat == "NTFS"; } catch (Exception) { return false; } })
                .OrderBy(d => HardDrive(d.Name) || d.AvailableFreeSpace < (60L << 30)).ThenBy(d => HardDrive(d.Name)).ThenByDescending(d => d.AvailableFreeSpace).FirstOrDefault();
            return (best != null ? best.RootDirectory.FullName : @"C:\") + @"Games\VIctyx";
        }

        [DllImport("kernel32.dll", CharSet = CharSet.Unicode, SetLastError = true)]
        static extern SafeFileHandle CreateFile(string name, uint access, uint share, IntPtr security, uint how, uint flags, IntPtr like);
        [DllImport("kernel32.dll", SetLastError = true)]
        static extern bool DeviceIoControl(SafeFileHandle device, uint code, int[] ask, int askSize, int[] answer, int answerSize, out int got, IntPtr overlapped);

        // Whether a drive (D:\) is a spinning disk, as Windows tells it; false where it does not.
        static bool HardDrive(string drive)
        {
            using (var volume = CreateFile(@"\\.\" + drive.TrimEnd('\\'), 0, 3, IntPtr.Zero, 3, 0, IntPtr.Zero))
            {
                if (volume.IsInvalid) return false;
                // IOCTL_STORAGE_QUERY_PROPERTY for StorageDeviceSeekPenaltyProperty: its answer is a version, a size and the flag.
                var answer = new int[3];
                int got;
                return DeviceIoControl(volume, 0x2D1400, new[] { 7, 0, 0 }, 12, answer, 12, out got, IntPtr.Zero) && got >= 9 && (answer[2] & 0xFF) != 0;
            }
        }

        void Build()
        {
            window = Load("Setup.xaml");
            // The launcher's styles and name, from its own window.
            var launcher = Load("Window.xaml");
            var name = (FrameworkElement)launcher.FindName("Wordmark");
            ((Panel)name.Parent).Children.Remove(name);
            window.Resources = launcher.Resources;
            Find<Grid>("Header").Children.Insert(0, name);
            Plates.Hook(window);
            Find<Grid>("Header").MouseLeftButtonDown += delegate { try { window.DragMove(); } catch (Exception) { } };
            Find<Button>("CloseButton").Click += delegate { window.Close(); };
            Find<Button>("OtherButton").Click += delegate { window.Close(); };
            window.Closing += (o, e) => { e.Cancel = busy; };
            Find<Button>("GoButton").Click += delegate { Go(); };
            if (removing)
            {
                var root = Root(Opt("folder"));
                var data = IOPath.Combine(IOPath.GetDirectoryName(root) ?? root, "VIctyx-data");
                window.Title = "Remove VIctyx";
                Say("Remove VIctyx?", "From " + root + ".\n\nYour saves, settings and prepared shaders stay in the data folder"
                    + (Directory.Exists(data) ? ", " + data + ". Delete that folder yourself if you no longer want them." : ".")
                    + (Directory.Exists(IOPath.Combine(root, @"bin\truekeys")) ? "\n\ntruekeys stays in your game folder. To take it out too, press Cancel and remove it under Add-ons in the launcher first." : ""));
                Find<StackPanel>("Choices").Visibility = Visibility.Collapsed;
                Find<Button>("GoButton").Content = "Remove";
                Find<Button>("OtherButton").Content = "Cancel";
                Find<Button>("OtherButton").Visibility = Visibility.Visible;
                return;
            }
            if (updating)
            {
                window.Title = "Update VIctyx";
                Find<TextBox>("Folder").Text = Opt("folder");
                window.ContentRendered += delegate { Go(); };
                return;
            }
            var box = Find<TextBox>("Folder");
            Find<Button>("BrowseButton").Click += delegate
            {
                using (var dlg = new System.Windows.Forms.FolderBrowserDialog())
                {
                    dlg.Description = "Where to install VIctyx";
                    if (dlg.ShowDialog() == System.Windows.Forms.DialogResult.OK) box.Text = dlg.SelectedPath;
                }
            };
            box.TextChanged += delegate { Look(); };
            box.Text = Opt("folder") != "" ? Opt("folder") : Suggested();
        }

        void Say(string title, string text) { Find<TextBlock>("Title").Text = title; Find<TextBlock>("Says").Text = text; }

        // The chosen folder: where it leads and whether it will do.
        void Look()
        {
            string root = "";
            long free = 0;
            var wrong = Try(() =>
            {
                root = Place(Find<TextBox>("Folder").Text);
                try { free = new DriveInfo(IOPath.GetPathRoot(root)).AvailableFreeSpace >> 30; } catch (Exception) { throw new SetupTrouble("That drive was not found."); }
            });
            var update = wrong == "" && IsOurs(root);
            Say((update ? "Update to VIctyx " : "Install VIctyx ") + Version,
                update ? "The version in this folder is replaced. Your saves, settings, key bindings and add-ons stay."
                       : "No game files are included: you need your own copy of the game. Choose a folder outside the game's.");
            Find<Button>("GoButton").Content = update ? "Update" : "Install";
            Find<Button>("GoButton").IsEnabled = wrong == "";
            Find<TextBlock>("Note").Text = wrong;
            Find<TextBlock>("Room").Text = wrong != "" ? "" : "Goes in " + root + ". Saves and prepared shaders go beside it and can grow to tens of GB (" + free + " GB free)." + (HardDrive(IOPath.GetPathRoot(root)) ? " This is a hard drive: the game can freeze while it loads. An SSD is better." : "");
        }

        void Go()
        {
            if (busy) return;
            if (finished)
            {
                if (!removing) Process.Start(new ProcessStartInfo { FileName = IOPath.Combine(installed, "VIctyx.exe"), WorkingDirectory = installed, UseShellExecute = false });
                window.Close();
                return;
            }
            busy = true;
            var folder = removing ? Opt("folder") : Find<TextBox>("Folder").Text;
            var desktop = Find<CheckBox>("Desktop").IsChecked == true;
            var experimental = Find<CheckBox>("Experimental").IsChecked == true;
            Working();
            var work = new Thread(() =>
            {
                var last = -1;
                var said = Try(() =>
                {
                    if (removing) Remove(folder);
                    else Install(folder, desktop, experimental, share =>
                    {
                        if ((int)(share * 200) == last) return;
                        last = (int)(share * 200);
                        window.Dispatcher.BeginInvoke(new Action(() => Find<Rectangle>("Bar").Width = share * Find<Grid>("Track").ActualWidth));
                    });
                });
                window.Dispatcher.BeginInvoke(new Action(() => { busy = false; Ended(said); }));
            });
            // (Windows' shortcut object wants it.)
            work.SetApartmentState(ApartmentState.STA);
            work.IsBackground = true;
            work.Start();
        }

        void Working()
        {
            Say(removing ? "Removing VIctyx" : updating ? "Updating to VIctyx " + Opt("name") : "Installing VIctyx " + Version, "This takes a few seconds.");
            Find<TextBlock>("Note").Text = "";
            Find<StackPanel>("Choices").Visibility = Visibility.Collapsed;
            Find<Grid>("Track").Visibility = removing ? Visibility.Collapsed : Visibility.Visible;
            Find<Button>("GoButton").IsEnabled = false;
            Find<Button>("CloseButton").IsEnabled = false;
            Find<Button>("OtherButton").Visibility = Visibility.Collapsed;
        }

        void Ended(string said)
        {
            Find<Button>("GoButton").IsEnabled = true;
            Find<Button>("CloseButton").IsEnabled = true;
            Find<Grid>("Track").Visibility = Visibility.Collapsed;
            if (said != "")
            {
                if (!removing && !updating) { Find<StackPanel>("Choices").Visibility = Visibility.Visible; Look(); }
                Say(removing ? "VIctyx was not removed" : updating ? "VIctyx was not updated" : "VIctyx was not installed", "");
                Find<TextBlock>("Note").Text = said;
                Find<Button>("GoButton").Content = "Try again";
                return;
            }
            finished = true;
            if (updating) { Go(); return; }
            if (removing)
            {
                Say("VIctyx is removed", "Your data folder was not touched.");
                Find<Button>("GoButton").Content = "Close";
                return;
            }
            Say("VIctyx is installed", "In the launcher, choose your game folder and press Launch. The first start prepares every shader at the title screen, which can take well over 15 minutes.");
            Find<Button>("GoButton").Content = "Open VIctyx";
            Find<Button>("OtherButton").Visibility = Visibility.Visible;
        }

        int Picture()
        {
            window.WindowStartupLocation = WindowStartupLocation.Manual; window.Left = -5000; window.Top = -5000;
            window.ShowInTaskbar = false; window.ShowActivated = false;
            window.Show();
            if (Opt("show") == "working") { Working(); Find<Rectangle>("Bar").Width = 300; }
            if (Opt("show") == "done") { Working(); Ended(""); }
            window.Dispatcher.Invoke(new Action(() => { }), System.Windows.Threading.DispatcherPriority.ApplicationIdle);
            Launcher.SavePng((FrameworkElement)window.Content, Opt("picture"));
            window.Close();
            return 0;
        }
    }
}
