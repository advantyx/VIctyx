// VIctyx setup. The launcher with a release packed into it (tools\release\package.ps1) is VIctyx-Setup.exe and
// installs that release; the installed launcher removes it again (--uninstall 1).
//
// It writes only below the chosen folder, two shortcuts and its line in Windows' list of apps, and needs no
// Administrator rights. `bin\files.txt` lists what a release brought, with each file's SHA-256: an update and a
// removal take away those files and no others (a player's controls.ini, add-ons and saves stay).
//
// Command line (for checks): --folder <folder>  --quiet 1 (no window)  --said <file> (the answer)
//                            --shortcuts 0 (neither shortcuts nor the line in Windows' list)
//                            --picture <png> --show <ready|working|done> (draws the window)

using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.IO;
using System.IO.Compression;
using System.Linq;
using System.Reflection;
using System.Security.Cryptography;
using System.Text.RegularExpressions;
using System.Threading;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Markup;
using System.Windows.Shapes;
using Microsoft.Win32;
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
        readonly bool removing;
        Window window;
        bool busy, finished;
        string installed = "";

        // Whether this start is a setup's and not the launcher's.
        public static bool Asked(string[] args)
        {
            return args.Contains("--uninstall")
                || Assembly.GetExecutingAssembly().GetManifestResourceNames().Contains(Payload);
        }

        public Setup(string[] args)
        {
            for (int i = 0; i + 1 < args.Length; i += 2)
                if (args[i].StartsWith("--")) opts[args[i].Substring(2)] = args[i + 1];
            removing = opts.ContainsKey("uninstall");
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
                var said = Try(() => { if (removing) Remove(Opt("folder")); else Install(Opt("folder"), true, x => { }); });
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
        static void TakeAway(string root)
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
                var path = Below(root, name);
                Delete(path);
                for (var up = IOPath.GetDirectoryName(path); up != null && up.Length > root.Length; up = IOPath.GetDirectoryName(up)) dirs.Add(up);
            }
            Delete(list);
            DeleteEmpty(dirs);
        }

        void Install(string chosen, bool desktop, Action<double> progress)
        {
            var root = Place(chosen);
            NothingRuns(root);
            using (var zip = new ZipArchive(Assembly.GetExecutingAssembly().GetManifestResourceStream(Payload), ZipArchiveMode.Read))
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
                    TakeAway(root);
                    // (The list goes last: with it in place everything it names is.)
                    foreach (var name in got.Keys.OrderBy(n => n.Equals(ListFile, StringComparison.OrdinalIgnoreCase)))
                    {
                        var to = Below(root, name);
                        Directory.CreateDirectory(IOPath.GetDirectoryName(to));
                        Delete(to);
                        File.Move(IOPath.Combine(part, name), to);
                    }
                }
                finally
                {
                    try { if (Directory.Exists(part)) Directory.Delete(part, true); DeleteEmpty(new[] { root }); } catch (Exception) { }
                }
                if (Opt("shortcuts") != "0") Register(root, size, desktop);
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
            TakeAway(root);
            // The add-ons the launcher fetched. (truekeys' files in the game folder are not touched.)
            foreach (var name in new[] { "dlss", "fsr", "truekeys" })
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

        static object Call(object on, string name, BindingFlags how, params object[] with) { return on.GetType().InvokeMember(name, how, null, on, with); }

        // Windows' own shortcut object for the file `at`.
        static object Link(string at)
        {
            return Call(Activator.CreateInstance(Type.GetTypeFromProgID("WScript.Shell")), "CreateShortcut", BindingFlags.InvokeMethod, at);
        }

        static void MakeLink(Environment.SpecialFolder where, string exe)
        {
            // (A folder a policy protects: the program is in place all the same.)
            try
            {
                var link = Link(Shortcut(where));
                Call(link, "TargetPath", BindingFlags.SetProperty, exe);
                Call(link, "WorkingDirectory", BindingFlags.SetProperty, IOPath.GetDirectoryName(exe));
                Call(link, "Save", BindingFlags.InvokeMethod);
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
                    if (File.Exists(at) && exe.Equals((string)Call(Link(at), "TargetPath", BindingFlags.GetProperty), StringComparison.OrdinalIgnoreCase)) File.Delete(at);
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
        // program grow to tens of GB.
        static string Suggested()
        {
            var known = Known();
            if (known != "" && IsOurs(known)) return known;
            var best = DriveInfo.GetDrives().Where(d => { try { return d.DriveType == DriveType.Fixed && d.IsReady && d.DriveFormat == "NTFS"; } catch (Exception) { return false; } })
                .OrderByDescending(d => d.AvailableFreeSpace).FirstOrDefault();
            return (best != null ? best.RootDirectory.FullName : @"C:\") + @"Games\VIctyx";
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
            Find<TextBlock>("Room").Text = wrong != "" ? "" : "Goes in " + root + ". Saves and prepared shaders go beside it and can grow to tens of GB (" + free + " GB free).";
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
            Working();
            var work = new Thread(() =>
            {
                var last = -1;
                var said = Try(() =>
                {
                    if (removing) Remove(folder);
                    else Install(folder, desktop, share =>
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
            Say(removing ? "Removing VIctyx" : "Installing VIctyx " + Version, "This takes a few seconds.");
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
                if (!removing) { Find<StackPanel>("Choices").Visibility = Visibility.Visible; Look(); }
                Say(removing ? "VIctyx was not removed" : "VIctyx was not installed", "");
                Find<TextBlock>("Note").Text = said;
                Find<Button>("GoButton").Content = "Try again";
                return;
            }
            finished = true;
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
