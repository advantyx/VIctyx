// VIctyx launcher: the Add-ons tab. AMD's FSR files, NVIDIA's DLSS files, Intel's XeSS files and truekeys do not
// come with VIctyx: each is fetched from its maker on a click, checked and put in its place.
//
// Every file is one fixed version, its size and SHA-256 written here: a file that differs is thrown away.

using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.IO;
using System.IO.Compression;
using System.Linq;
using System.Net;
using System.Security.Cryptography;
using System.Text;
using System.Threading;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Input;

namespace VIctyx
{
    class AddOnFile
    {
        public string Url, Name, Sha256;
        public long Size;
        public AddOnFile(string url, long size, string sha256)
        {
            Url = url; Size = size; Sha256 = sha256;
            Name = url.Substring(url.LastIndexOf('/') + 1);
        }
    }

    class AddOn
    {
        public string Key, Title, Text, Licence, LicenceUrl;
        public AddOnFile[] Files;
        // The row's parts.
        public Button Button;
        public TextBlock Said;
        public volatile bool Busy, Stop;
        public string Problem = "";
        public long Size { get { return Files.Sum(f => f.Size); } }
    }

    // What went wrong, in words for the row.
    class AddOnTrouble : Exception { public AddOnTrouble(string text) : base(text) { } }

    partial class Launcher
    {
        const string AmdFiles = "https://raw.githubusercontent.com/GPUOpen-LibrariesAndSDKs/FidelityFX-SDK/v2.4.0/Kits/FidelityFX/signedbin/";
        const string NvidiaFiles = "https://raw.githubusercontent.com/NVIDIA/DLSS/v310.9.16/lib/Windows_x86_64/rel/";

        const string IntelFiles = "https://raw.githubusercontent.com/intel/xess/v3.0.2/bin/";

        // (A new version: its tag in the address, and each file's size and SHA-256.)
        readonly AddOn[] addOns =
        {
            new AddOn
            {
                Key = "dlss", Title = "NVIDIA DLSS", Text = "Upscaling and frame generation for NVIDIA RTX cards. Version 310.9.16, from NVIDIA's GitHub page.",
                Licence = "Installing means you accept NVIDIA's license.", LicenceUrl = "https://github.com/NVIDIA/DLSS/blob/v310.9.16/LICENSE.txt",
                Files = new[]
                {
                    new AddOnFile(NvidiaFiles + "nvngx_dlss.dll", 58956912, "d00b5b0ab29c3ca101b70c3a5ecb3a01b7ef33766a3383a28a18623083e6123e"),
                    new AddOnFile(NvidiaFiles + "nvngx_dlssg.dll", 7506544, "8d59d49b36410dd6b62fef2503a5871d347415bd85d943fa0848563a95dd50c7"),
                },
            },
            new AddOn
            {
                Key = "fsr", Title = "AMD FSR", Text = "Upscaling and frame generation for any card. FidelityFX 2.4.0, from AMD's GitHub page.",
                Licence = "Installing means you accept AMD's license.", LicenceUrl = "https://github.com/GPUOpen-LibrariesAndSDKs/FidelityFX-SDK/tree/v2.4.0",
                Files = new[]
                {
                    new AddOnFile(AmdFiles + "amd_fidelityfx_loader_dx12.dll", 39184, "e2191d3c0828be45eb8affd4e3ec0378f2293adc345b772a7170edcf3b021ecb"),
                    new AddOnFile(AmdFiles + "amd_fidelityfx_framegeneration_dx12.dll", 29679376, "e6843252f58b0341a0d80f6a20bc0d840643ee95bc48c22cac08745344577bb6"),
                    new AddOnFile(AmdFiles + "amd_fidelityfx_upscaler_dx12.dll", 57664272, "aad4fccccb29084a655f9a4f9f613bd22c8c03fb4a0f8840148cc6543b4ccace"),
                },
            },
            new AddOn
            {
                Key = "xess", Title = "Intel XeSS frame generation", Text = "Another way to generate frames, on any card: 2x, or up to 4x on Intel Arc. Pick it in the game: F10, Frames, Frame generator. Version 3.0.2, from Intel's GitHub page.",
                Licence = "Installing means you accept Intel's license.", LicenceUrl = "https://github.com/intel/xess/blob/v3.0.2/LICENSE.txt",
                Files = new[]
                {
                    new AddOnFile(IntelFiles + "libxess_fg.dll", 22957432, "ec5e0c65e075570c6ede72618bb666d0be0c2e10b2ea9762c0fe8cb8e375ab27"),
                    new AddOnFile(IntelFiles + "libxell.dll", 415368, "d2030dcd694fda8f2ec7e044b13e6db8f0b56d4ba9113a5efad334e3f3ded8c7"),
                },
            },
            new AddOn
            {
                Key = "truekeys", Title = "truekeys",
                Text = "Full keyboard and mouse controls, with key icons in the game, by FiveNine. Version 0.4.4. Controllers stop working while it is installed. Adds files to your game folder and keeps the game's own; Remove puts it back.",
                Licence = "Free software under the GPL.", LicenceUrl = "https://github.com/FiveNine/truekeys",
                Files = new[] { new AddOnFile("https://github.com/FiveNine/truekeys/releases/download/v0.4.4/truekeys-0.4.4-windows.zip", 2232857, "07aca668f166bd896512e932180bb188855a1e194add10555a74284da28ce8d5") },
            },
        };

        void AddOnsPage()
        {
            Page("Add-ons");
            var sec = Section("Made by others. Each is downloaded from its maker when you press Install, and checked");
            foreach (var one in addOns)
            {
                var a = one;
                a.Button = new Button { Style = (Style)window.FindResource("Ghost"), Height = 30, MinWidth = 96 };
                a.Button.Click += delegate { AddOnPressed(a); };
                var texts = (StackPanel)Option(sec, null, a.Title, a.Text, a.Button).Children[0];
                var link = Text(a.Licence + " Read it here.", 12, "Dim", false);
                link.TextDecorations = TextDecorations.Underline; link.Cursor = Cursors.Hand; link.Margin = new Thickness(0, 4, 0, 0);
                link.HorizontalAlignment = HorizontalAlignment.Left;
                link.MouseLeftButtonUp += delegate { try { Process.Start(a.LicenceUrl); } catch (Exception) { } };
                texts.Children.Add(link);
                a.Said = Text("", 12, "Warn", false);
                a.Said.Margin = new Thickness(0, 4, 0, 0); a.Said.Visibility = Visibility.Collapsed;
                texts.Children.Add(a.Said);
            }
        }

        // Before a start that would scale up with nothing to do it: offers the files, once for an automatic choice.
        // False where the start waits (for the player's answer or the download).
        bool UpscalerThere()
        {
            int up = picks["Upscaler"].SelectedIndex;
            if (up == 1 || up == 2 && FsrDir() != "" || up == 3 && DlssDir() != "" || up == 0 && (FsrDir() != "" || DlssDir() != "" || upscalerAsked)) return true;
            var a = addOns.First(x => x.Key == (up == 3 || up == 0 && Nvidia() ? "dlss" : "fsr"));
            var say = a.Title + " is not installed. It renders the game smaller and scales it up, which makes it much faster.\n\nDownload it now, " + (a.Size + 500000) / 1000000 + " MB from its maker? " + a.Licence + " It can be read under Add-ons.\n\nNo starts the game without it.";
            var answer = MessageBox.Show(window, say, "VIctyx", MessageBoxButton.YesNoCancel, MessageBoxImage.Question);
            if (answer == MessageBoxResult.No) { upscalerAsked = true; return true; }
            if (answer == MessageBoxResult.Yes) { tabs["Add-ons"].IsChecked = true; AddOnPressed(a); }
            return false;
        }
        bool upscalerAsked;

        string AddOnDir(AddOn a) { return System.IO.Path.Combine(binDir, a.Key); }

        // DLSS's files: bin\dlss.
        string DlssDir()
        {
            var d = System.IO.Path.Combine(binDir, "dlss");
            return File.Exists(System.IO.Path.Combine(d, "nvngx_dlss.dll")) ? d : "";
        }

        bool Installed(AddOn a)
        {
            if (a.Key == "truekeys") return TrueKeysIn(GameDir());
            var d = a.Key == "fsr" ? FsrDir() : a.Key == "dlss" ? DlssDir() : AddOnDir(a);
            return d != "" && a.Files.All(f => File.Exists(System.IO.Path.Combine(d, f.Name)));
        }

        // truekeys stands in for this DLL of the game and passes its calls on (its installer's `LOADER`, `MARK`).
        const string TrueKeysFile = "amd_fidelityfx_loader_xbox.dll", TrueKeysMark = "truekeys_dll_main";
        string trueKeysSeen = "";
        bool trueKeysThere;

        bool TrueKeysIn(string dir)
        {
            try
            {
                if (dir == "") return false;
                var f = new FileInfo(System.IO.Path.Combine(dir, TrueKeysFile));
                if (!f.Exists) return false;
                var seen = f.FullName + "|" + f.Length + "|" + f.LastWriteTimeUtc.Ticks;
                if (seen != trueKeysSeen)
                {
                    trueKeysThere = Encoding.GetEncoding(28591).GetString(File.ReadAllBytes(f.FullName)).Contains(TrueKeysMark);
                    trueKeysSeen = seen;
                }
                return trueKeysThere;
            }
            catch (Exception) { return false; }
        }

        // The rows as they stand.
        void AddOnsShow()
        {
            foreach (var a in addOns)
            {
                if (a.Busy) continue;
                var there = Installed(a);
                // (Files that came with VIctyx or lie beside a source tree are not the launcher's to remove.)
                var ours = there && (a.Key == "truekeys" || File.Exists(System.IO.Path.Combine(AddOnDir(a), a.Files[0].Name)));
                a.Button.Content = !there ? "Install (" + Math.Max(1, (a.Size + 500000) / 1000000) + " MB)" : ours ? "Remove" : "Installed";
                a.Button.IsEnabled = (!there || ours) && started == null;
                a.Said.Text = a.Problem;
                a.Said.Visibility = a.Problem != "" ? Visibility.Visible : Visibility.Collapsed;
            }
        }

        void AddOnPressed(AddOn a)
        {
            if (a.Busy) { a.Stop = true; a.Button.IsEnabled = false; return; }
            var remove = Installed(a);
            if (remove && a.Key == "truekeys"
                && MessageBox.Show(window, "Remove truekeys from the game folder? Your own key bindings (truekeys.ini) are removed with it.", "VIctyx", MessageBoxButton.YesNo, MessageBoxImage.Question) != MessageBoxResult.Yes) return;
            a.Problem = ""; a.Stop = false; a.Busy = true;
            a.Said.Visibility = Visibility.Collapsed;
            a.Button.Content = remove ? "Removing" : "Cancel (0%)";
            a.Button.IsEnabled = !remove;
            Update();
            var game = GameDir();
            var work = new Thread(() =>
            {
                string problem = AddOnDo(a, remove, game, share => window.Dispatcher.BeginInvoke(new Action(() =>
                {
                    if (a.Busy && !a.Stop) a.Button.Content = share < 100 ? "Cancel (" + share + "%)" : "Installing";
                })));
                window.Dispatcher.BeginInvoke(new Action(() => { a.Problem = problem; a.Busy = false; Update(); }));
            });
            work.IsBackground = true;
            work.Start();
        }

        // Installs or removes it; what went wrong, or nothing.
        string AddOnDo(AddOn a, bool remove, string game, Action<int> progress)
        {
            try
            {
                if (Process.GetProcessesByName("victyx-engine").Length > 0) throw new AddOnTrouble("Close the game first.");
                if (remove) AddOnRemove(a, game); else AddOnInstall(a, game, progress);
                return "";
            }
            catch (OperationCanceledException) { return ""; }
            catch (AddOnTrouble e) { return e.Message; }
            catch (WebException e)
            {
                var answer = e.Response as HttpWebResponse;
                return answer != null ? "The download page answered " + (int)answer.StatusCode + ". Try again later." : "The download did not get through. Check your internet connection and try again.";
            }
            catch (UnauthorizedAccessException) { return "Windows did not allow writing there. Move VIctyx or the game out of a protected folder such as Program Files."; }
            catch (IOException e) { return "The files could not be written: " + e.Message; }
            catch (Exception e) { return "It did not work: " + e.Message; }
        }

        void AddOnInstall(AddOn a, string game, Action<int> progress)
        {
            if (a.Key == "truekeys" && !File.Exists(System.IO.Path.Combine(game, "game_scarlett_master.exe"))) throw new AddOnTrouble("Choose your game folder first (Main tab).");
            // Everything is fetched and checked beside its place, and only then moved there.
            var part = AddOnDir(a) + ".part";
            if (Directory.Exists(part)) Directory.Delete(part, true);
            Directory.CreateDirectory(part);
            try
            {
                long had = 0;
                foreach (var f in a.Files)
                {
                    long before = had;
                    Fetch(a, f, System.IO.Path.Combine(part, f.Name), now => progress((int)Math.Min(99, (before + now) * 100 / a.Size)));
                    had += f.Size;
                }
                progress(100);
                var dir = AddOnDir(a);
                if (a.Key == "truekeys")
                {
                    var zip = System.IO.Path.Combine(part, a.Files[0].Name);
                    ZipFile.ExtractToDirectory(zip, part);
                    File.Delete(zip);
                    TrueKeysInstaller(part);
                    if (Directory.Exists(dir)) Directory.Delete(dir, true);
                    Directory.Move(part, dir);
                    TrueKeysRun(dir, "--install", game);
                    if (!TrueKeysIn(game)) throw new AddOnTrouble("truekeys' installer ended, but truekeys is not in the game folder.");
                    return;
                }
                Directory.CreateDirectory(dir);
                foreach (var f in a.Files)
                {
                    var to = System.IO.Path.Combine(dir, f.Name);
                    if (File.Exists(to)) File.Delete(to);
                    File.Move(System.IO.Path.Combine(part, f.Name), to);
                }
            }
            finally { try { if (Directory.Exists(part)) Directory.Delete(part, true); } catch (Exception) { } }
        }

        void AddOnRemove(AddOn a, string game)
        {
            var dir = AddOnDir(a);
            if (a.Key == "truekeys")
            {
                if (!Directory.Exists(dir)) throw new AddOnTrouble("truekeys was not installed from here. Remove it with its own installer.");
                TrueKeysRun(dir, "--uninstall", game);
                Directory.Delete(dir, true);
                return;
            }
            foreach (var f in a.Files) File.Delete(System.IO.Path.Combine(dir, f.Name));
            if (!Directory.EnumerateFileSystemEntries(dir).Any()) Directory.Delete(dir);
        }

        // One file from its maker: refused unless it is the very file written above.
        void Fetch(AddOn a, AddOnFile f, string to, Action<long> progress)
        {
            ServicePointManager.SecurityProtocol |= SecurityProtocolType.Tls12;
            // (--source <address>, for checks: the files are taken from there. They are held to the same SHA-256.)
            var url = opts.ContainsKey("source") ? opts["source"].TrimEnd('/') + "/" + f.Name : f.Url;
            var ask = (HttpWebRequest)WebRequest.Create(url);
            ask.Timeout = 30000; ask.ReadWriteTimeout = 30000;
            ask.UserAgent = "Mozilla/5.0";
            using (var sha = SHA256.Create())
            using (var answer = ask.GetResponse())
            using (var from = answer.GetResponseStream())
            {
                using (var file = File.Create(to))
                {
                    var some = new byte[1 << 16];
                    long had = 0; int n; var last = -1L;
                    while ((n = from.Read(some, 0, some.Length)) > 0)
                    {
                        if (a.Stop) throw new OperationCanceledException();
                        had += n;
                        if (had > f.Size) break;
                        file.Write(some, 0, n);
                        sha.TransformBlock(some, 0, n, null, 0);
                        if (had * 100 / f.Size != last) { last = had * 100 / f.Size; progress(had); }
                    }
                    sha.TransformFinalBlock(some, 0, 0);
                    var got = string.Concat(sha.Hash.Select(b => b.ToString("x2")));
                    if (had != f.Size || got != f.Sha256)
                        throw new AddOnTrouble(had < f.Size ? "The download broke off. Try again." : "The downloaded file is not the one expected, so it was thrown away.");
                }
            }
        }

        static string TrueKeysInstaller(string dir)
        {
            var exe = Directory.GetFiles(dir, "truekeys-installer.exe", SearchOption.AllDirectories).FirstOrDefault();
            if (exe == null) throw new AddOnTrouble("truekeys' installer is missing. Antivirus programs sometimes take it away; allow it and try again.");
            return exe;
        }

        // truekeys' own installer, without its window.
        void TrueKeysRun(string dir, string what, string game)
        {
            var exe = TrueKeysInstaller(dir);
            var ask = new ProcessStartInfo
            {
                FileName = exe, Arguments = what + " " + Quote(game), WorkingDirectory = System.IO.Path.GetDirectoryName(exe),
                UseShellExecute = false, CreateNoWindow = true, RedirectStandardOutput = true, RedirectStandardError = true,
            };
            Process p;
            try { p = Process.Start(ask); }
            catch (System.ComponentModel.Win32Exception) { throw new AddOnTrouble("Windows or an antivirus program did not let truekeys' installer start."); }
            using (p)
            {
                var wrong = p.StandardError.ReadToEndAsync();
                p.StandardOutput.ReadToEnd();
                p.WaitForExit();
                if (p.ExitCode == 0) return;
                var why = wrong.Result.Trim();
                throw new AddOnTrouble("truekeys' installer stopped: " + (why == "" ? "code " + p.ExitCode : why.Replace("error: ", "")));
            }
        }
    }
}
