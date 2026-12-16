// VIctyx launcher: the Updates tab. A newer release of VIctyx is fetched from its page on GitHub when the player asks,
// or by itself where that is ticked (it is only looked for by default), and put in place by the setup's own code (Setup.cs, --update).
//
// Two kinds: stable releases, and experimental builds (GitHub's "pre-releases"), which are made from newer code. Before an
// experimental build goes over a stable release, that release is kept beside it (bin\kept\stable.zip), so the way back works
// without a download. A copy built from source has no bin\release.txt and is left alone.
//
// A download is held to the size and SHA-256 that GitHub gives for it.

using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.IO;
using System.Linq;
using System.Net;
using System.Reflection;
using System.Text;
using System.Text.RegularExpressions;
using System.Threading;
using System.Web.Script.Serialization;
using System.Windows;
using System.Windows.Controls;

namespace VIctyx
{
    // What a release says of itself (bin\release.txt: "key=value" a line, from tools\release\package.ps1).
    class ReleaseCard
    {
        public string Tag = "", Name = "", Channel = "";
        public bool Experimental { get { return Channel == "experimental"; } }

        public static ReleaseCard Of(string text)
        {
            var card = new ReleaseCard();
            foreach (Match m in Regex.Matches(text, @"^(\w+)=([^\r\n]*?)\r?$", RegexOptions.Multiline))
                switch (m.Groups[1].Value)
                {
                    case "tag": card.Tag = m.Groups[2].Value; break;
                    case "name": card.Name = m.Groups[2].Value; break;
                    case "channel": card.Channel = m.Groups[2].Value; break;
                }
            return card.Tag == "" || card.Name == "" ? null : card;
        }

        public static ReleaseCard In(string root)
        {
            try { return Of(File.ReadAllText(Path.Combine(root, @"bin\release.txt"))); } catch (Exception) { return null; }
        }
    }

    // A release on the page.
    class OnPage
    {
        public string Tag, Name, Page;
        public bool Experimental;
        public DateTime When;
        public AddOnFile Zip;
    }

    partial class Launcher
    {
        const string ReleasesOf = "https://api.github.com/repos/advantyx/VIctyx/releases?per_page=40";
        const string DownloadsOf = "https://github.com/advantyx/VIctyx/releases/download/";

        ReleaseCard own;
        readonly AddOn updating = new AddOn { Key = "update" };
        Button updateButton, backButton;
        TextBlock updateSaid;
        Grid backRow;
        OnPage found;
        string updateText = "";

        string KeptStable { get { return Path.Combine(binDir, @"kept\stable.zip"); } }

        void UpdatesPage()
        {
            own = ReleaseCard.In(root);
            Page("Updates");
            var sec = Section(null);
            updateButton = new Button { Style = (Style)window.FindResource("Ghost"), Height = 30, MinWidth = 96, Content = "Check now" };
            updateButton.Click += delegate { UpdatePressed(); };
            var row = Option(sec, null, own == null ? "VIctyx, built from source" : "VIctyx " + own.Name, "", updateButton);
            updateSaid = Text("", 12, "Dim", false);
            updateSaid.Margin = new Thickness(0, 2, 0, 0);
            ((StackPanel)row.Children[0]).Children.Add(updateSaid);
            Option(sec, null, "Which versions", "Stable releases are tested longest. Experimental builds have new work sooner, and may have new problems.", Pick("Versions", new[] { "Stable releases", "Experimental builds" }, 170));
            Option(sec, "CheckUpdates", "Check for updates automatically", "Looks for a new version on GitHub each time the launcher opens, and puts a dot on this tab when there is one. Nothing is installed until you press Update.", null);
            checks["CheckUpdates"].IsChecked = true;
            Option(sec, "AutoUpdate", "Install updates automatically", "Installs a new version when the launcher opens. Saves, settings and add-ons stay. Some updates prepare shaders again.", null);
            backButton = new Button { Style = (Style)window.FindResource("Ghost"), Height = 30, MinWidth = 96, Content = "Go back" };
            backButton.Click += delegate { BackToStable(); };
            backRow = Option(sec, null, "Go back to the stable version", "Use this if an experimental build gives you trouble. Saves, settings and add-ons stay; shaders may be prepared again.", backButton);
            UpdatesShow();
        }

        void UpdatesShow()
        {
            var can = own != null && started == null;
            Dim("AutoUpdate", own != null);
            // (Installing them looks for them as well.)
            Dim("CheckUpdates", own != null && !On("AutoUpdate"));
            Badge("Updates", found != null ? "VIctyx " + found.Name + " is available" : "");
            picks["Versions"].IsEnabled = own != null;
            // (With the line above it.)
            var rowsHere = ((StackPanel)backRow.Parent).Children;
            rowsHere[rowsHere.IndexOf(backRow) - 1].Visibility = backRow.Visibility = own != null && own.Experimental ? Visibility.Visible : Visibility.Collapsed;
            backButton.IsEnabled = can && !updating.Busy;
            updateButton.IsEnabled = can && !updating.Stop;
            if (!updating.Busy) updateButton.Content = found != null ? "Update" : "Check now";
            updateSaid.Text = updateText != "" ? updateText : own == null ? "Update it with git and build it again." : own.Experimental ? "An experimental build." : "A stable release.";
        }

        // The releases on the page, newest first; those without a package this launcher can check are left out.
        internal static List<OnPage> Releases(string json)
        {
            var all = new List<OnPage>();
            foreach (var one in new JavaScriptSerializer { MaxJsonLength = 1 << 24 }.Deserialize<List<Dictionary<string, object>>>(json))
            {
                if (Equals(one["draft"], true) || one["published_at"] == null) continue;
                var r = new OnPage
                {
                    Tag = (string)one["tag_name"], Name = one["name"] as string, Page = (string)one["html_url"], Experimental = Equals(one["prerelease"], true),
                    When = DateTime.Parse((string)one["published_at"], Inv, System.Globalization.DateTimeStyles.RoundtripKind),
                };
                if (string.IsNullOrEmpty(r.Name)) r.Name = r.Tag;
                if (r.Name.StartsWith("VIctyx ")) r.Name = r.Name.Substring(7);
                foreach (Dictionary<string, object> a in (System.Collections.IEnumerable)one["assets"])
                {
                    object digest;
                    var sha = Regex.Match(a.TryGetValue("digest", out digest) ? digest as string ?? "" : "", "^sha256:([0-9a-f]{64})$");
                    var url = (string)a["browser_download_url"];
                    if (Regex.IsMatch((string)a["name"], @"^VIctyx-(?!Setup)[\w.-]+\.zip$") && sha.Success && url.StartsWith(DownloadsOf, StringComparison.Ordinal))
                        r.Zip = new AddOnFile(url, Convert.ToInt64(a["size"], Inv), sha.Groups[1].Value);
                }
                if (r.Zip != null) all.Add(r);
            }
            return all.OrderByDescending(r => r.When).ToList();
        }

        // The release to go to from `tag`, or null where nothing newer of that kind is there. A release that is not
        // on the page (not out yet, or taken down) is compared by the number in its tag.
        internal static OnPage Newer(List<OnPage> all, string tag, bool experimental)
        {
            var now = all.FirstOrDefault(r => r.Tag == tag);
            var best = all.FirstOrDefault(r => experimental || !r.Experimental);
            if (best == null || best.Tag == tag) return null;
            if (now != null) return best.When > now.When ? best : null;
            var own = Number(tag); var its = Number(best.Tag);
            return own == null || its == null || its > own ? best : null;
        }

        // beta-0.2: 0.2.0; experimental-0.2.1: 0.2.1; null where a tag holds no number.
        static Version Number(string tag)
        {
            var m = Regex.Match(tag, @"(\d+)\.(\d+)(?:\.(\d+))?$");
            return m.Success ? new Version(int.Parse(m.Groups[1].Value, Inv), int.Parse(m.Groups[2].Value, Inv), m.Groups[3].Success ? int.Parse(m.Groups[3].Value, Inv) : 0) : null;
        }

        string ReadReleases()
        {
            // (--releases <file>, for checks.)
            if (opts.ContainsKey("releases")) return File.ReadAllText(opts["releases"]);
            ServicePointManager.SecurityProtocol |= SecurityProtocolType.Tls12;
            var ask = (HttpWebRequest)WebRequest.Create(ReleasesOf);
            ask.Timeout = 20000; ask.ReadWriteTimeout = 20000; ask.UserAgent = "VIctyx-launcher"; ask.Accept = "application/vnd.github+json";
            using (var answer = ask.GetResponse())
            using (var text = new StreamReader(answer.GetResponseStream(), Encoding.UTF8)) return text.ReadToEnd();
        }

        static string Wrong(Exception e)
        {
            if (e is AddOnTrouble) return e.Message;
            var web = e as WebException;
            if (web != null && web.Response is HttpWebResponse) return "GitHub answered " + (int)((HttpWebResponse)web.Response).StatusCode + ". Try again later.";
            if (web != null) return "GitHub could not be reached. Check your internet connection and try again.";
            if (e is UnauthorizedAccessException) return "Windows did not allow writing beside VIctyx. Move it out of a protected folder such as Program Files.";
            return "It did not work: " + e.Message;
        }

        // Runs `work` off the window; what it returns is done on the window afterwards.
        void Updating(string button, Func<Action> work)
        {
            if (updating.Busy) return;
            updating.Busy = true; updating.Stop = false; updateText = "";
            updateButton.Content = button;
            Update();
            var thread = new Thread(() =>
            {
                Action then;
                try { then = work(); }
                catch (OperationCanceledException) { then = null; }
                catch (Exception e) { var said = Wrong(e); then = () => updateText = said; }
                window.Dispatcher.BeginInvoke(new Action(() =>
                {
                    updating.Busy = false; updating.Stop = false;
                    if (then != null) then();
                    Update();
                }));
            });
            thread.IsBackground = true;
            thread.Start();
        }

        void UpdatePressed()
        {
            if (updating.Busy) { updating.Stop = true; UpdatesShow(); return; }
            if (found != null) Get(found); else Check(false);
        }

        // Looks for a newer release; `install` puts it in place at once.
        void Check(bool install)
        {
            if (own == null) return;
            var experimental = picks["Versions"].SelectedIndex == 1;
            Updating("Checking", () =>
            {
                var newer = Newer(Releases(ReadReleases()), own.Tag, experimental);
                return () =>
                {
                    found = newer;
                    updateText = newer == null ? "This is the newest version." : "VIctyx " + newer.Name + " is ready to install (" + Math.Max(1, newer.Zip.Size / 1000000) + " MB).";
                    if (install && newer != null && started == null) Get(newer);
                };
            });
        }

        // Fetches a release and hands over to the setup.
        void Get(OnPage release)
        {
            Updating("Cancel (0%)", () =>
            {
                var zip = Path.Combine(UpdateDir(), "release.zip");
                Fetch(updating, release.Zip, zip, now => window.Dispatcher.BeginInvoke(new Action(() => { if (updating.Busy && !updating.Stop) updateButton.Content = "Cancel (" + now * 100 / release.Zip.Size + "%)"; })));
                return () => HandOver(zip, release.Name);
            });
        }

        void BackToStable()
        {
            // (Busy: the look for updates at the start must not install one behind the question.)
            updating.Busy = true;
            var yes = MessageBox.Show(window, "Go back to the stable version? Saves, settings and add-ons stay.", "VIctyx", MessageBoxButton.YesNo, MessageBoxImage.Question) == MessageBoxResult.Yes;
            updating.Busy = false;
            if (!yes) { Update(); return; }
            // (Or the next start would bring the experimental build again. `loading`: no look for updates from here.)
            loading = true;
            picks["Versions"].SelectedIndex = 0;
            loading = false;
            found = null;
            if (File.Exists(KeptStable))
            {
                var zip = Path.Combine(UpdateDir(), "release.zip");
                try { File.Copy(KeptStable, zip); } catch (Exception e) { updateText = Wrong(e); Update(); return; }
                HandOver(zip, "stable");
                return;
            }
            Updating("Checking", () =>
            {
                var stable = Releases(ReadReleases()).FirstOrDefault(r => !r.Experimental);
                if (stable == null) throw new AddOnTrouble("No stable release was found on GitHub.");
                return () => window.Dispatcher.BeginInvoke(new Action(() => Get(stable)));
            });
        }

        // An empty folder beside the program for the download and the copy of the launcher that puts it in place.
        string UpdateDir()
        {
            var dir = Path.Combine(root, ".update");
            if (Directory.Exists(dir)) Directory.Delete(dir, true);
            Directory.CreateDirectory(dir);
            return dir;
        }

        // A running program's file cannot be replaced: a copy of the launcher does it once this one has closed, and
        // opens the new one.
        void HandOver(string zip, string name)
        {
            if (started != null || Process.GetProcessesByName("victyx-engine").Length > 0) { updateText = "Close the game first."; return; }
            // (The saves kept first: an update that goes wrong cannot take them.)
            try { Checkpoint("before-" + name); }
            catch (Exception e) { updateText = "Not updated: the saves checkpoint before it failed (" + e.Message + ")."; return; }
            try
            {
                SaveState();
                var runner = Path.Combine(Path.GetDirectoryName(zip), "VIctyx-update.exe");
                File.Copy(Assembly.GetExecutingAssembly().Location, runner, true);
                Process.Start(new ProcessStartInfo
                {
                    FileName = runner, WorkingDirectory = Path.GetDirectoryName(zip), UseShellExecute = false,
                    Arguments = "--update " + Quote(zip) + " --folder " + Quote(root) + " --name " + Quote(name) + " --after " + Process.GetCurrentProcess().Id,
                });
                window.Close();
            }
            catch (Exception e) { updateText = Wrong(e); }
        }

        // Experimental builds or not, asked once: the setup's switch where this copy was installed by a setup that had
        // it, else a question at the first start of a launcher that has it (a copy installed before it was asked).
        // Stable releases come out rarely, so without the question many players would never see newer work.
        bool versionsAsked;

        void VersionsOnce()
        {
            if (versionsAsked || opts.ContainsKey("picture") || opts.ContainsKey("print") || opts.ContainsKey("go")) return;
            var file = Path.Combine(root, Setup.VersionsFile);
            string fromSetup = null;
            try { if (File.Exists(file)) { fromSetup = File.ReadAllText(file).Trim(); File.Delete(file); } } catch (Exception) { }
            bool experimental;
            if (fromSetup == "experimental" || fromSetup == "stable") experimental = fromSetup == "experimental";
            else
            {
                var answer = MessageBox.Show(window,
                    "VIctyx has two kinds of updates.\n\n" +
                    "Stable releases are tested longest and come out every few weeks.\n" +
                    "Experimental builds bring speed-ups and fixes sooner, often several times a week, and are tested for less time.\n\n" +
                    "Get experimental builds as well? You can change this under Updates, and go back to the stable version there at any time.",
                    "VIctyx updates", MessageBoxButton.YesNo, MessageBoxImage.Question, MessageBoxResult.No);
                experimental = answer == MessageBoxResult.Yes;
            }
            versionsAsked = true;
            // (Set quietly: the look for updates that follows in UpdatesBegin uses it.)
            loading = true;
            picks["Versions"].SelectedIndex = experimental ? 1 : 0;
            loading = false;
            try { SaveState(); } catch (Exception) { }
            UpdatesShow();
        }

        // At the launcher's start: what the last update left is taken away, and a new version looked for unless that is off.
        void UpdatesBegin()
        {
            if (own == null) return;
            VersionsOnce();
            var left = Path.Combine(root, ".update");
            ThreadPool.QueueUserWorkItem(delegate
            {
                // (The copy that opened this launcher may take a moment to close.)
                for (var i = 0; i < 20 && Directory.Exists(left) && !updating.Busy; i++)
                    try { Directory.Delete(left, true); } catch (Exception) { Thread.Sleep(500); }
                window.Dispatcher.BeginInvoke(new Action(() => { if (!updating.Busy && (On("AutoUpdate") || On("CheckUpdates"))) Check(On("AutoUpdate")); }));
            });
        }
    }
}
