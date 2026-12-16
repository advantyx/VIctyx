// VIctyx launcher: the player's own presets. "Save as preset" under the presets keeps every setting of the window
// under a name; it is then a preset like the others, below them, and a right click deletes it. They are kept with
// the window's other choices (UserPresets in VIctyx.json).

using System;
using System.Collections;
using System.Collections.Generic;
using System.Linq;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Input;

namespace VIctyx
{
    partial class Launcher
    {
        // (Choices of the window that are no part of a preset: how it updates, mods, the log window.)
        static readonly string[] NotInPresets = { "Versions", "AutoUpdate", "CheckUpdates", "NoMods", "ShowLog", "Stay" };
        const string UserKey = "user:";

        readonly List<KeyValuePair<string, Dictionary<string, object>>> userPresets = new List<KeyValuePair<string, Dictionary<string, object>>>();
        StackPanel saveRow;

        Dictionary<string, object> Snapshot()
        {
            var v = new Dictionary<string, object>();
            foreach (var kv in picks) if (!NotInPresets.Contains(kv.Key)) v[kv.Key] = kv.Value.SelectedIndex;
            foreach (var kv in checks) if (!NotInPresets.Contains(kv.Key)) v[kv.Key] = kv.Value.IsChecked == true;
            v["Sens"] = sens.Text.Trim(); v["Stream"] = stream.Text.Trim(); v["Card"] = card.Text.Trim(); v["More"] = more.Text;
            return v;
        }

        void UserPresetApply(string name)
        {
            var found = userPresets.FirstOrDefault(p => p.Key == name);
            if (found.Value == null) return;
            loading = true;
            foreach (var kv in found.Value)
            {
                try
                {
                    if (picks.ContainsKey(kv.Key) && !NotInPresets.Contains(kv.Key))
                    {
                        var i = Convert.ToInt32(kv.Value, Inv);
                        if (i >= 0 && i < picks[kv.Key].Items.Count) picks[kv.Key].SelectedIndex = i;
                    }
                    else if (checks.ContainsKey(kv.Key) && !NotInPresets.Contains(kv.Key) && kv.Value is bool) checks[kv.Key].IsChecked = (bool)kv.Value;
                    else if (kv.Key == "Sens") sens.Text = Convert.ToString(kv.Value, Inv);
                    else if (kv.Key == "Stream") stream.Text = Convert.ToString(kv.Value, Inv);
                    else if (kv.Key == "Card") card.Text = Convert.ToString(kv.Value, Inv);
                    else if (kv.Key == "More") more.Text = Convert.ToString(kv.Value, Inv);
                }
                catch (Exception) { }
            }
            presetButtons[UserKey + name].IsChecked = true;
            loading = false;
            Update();
        }

        // The preset's button, before the save row.
        void UserPresetButton(string name)
        {
            var key = UserKey + name;
            var holder = Find<StackPanel>("Presets");
            var rb = new RadioButton { Style = (Style)window.FindResource("Preset"), GroupName = "preset", Tag = key };
            var inner = new StackPanel();
            inner.Children.Add(Text(name, 14.5, "Text", true));
            var said = Text("Your preset. Right-click to delete it.", 12, "Dim", false);
            said.Margin = new Thickness(0, 4, 0, 0);
            inner.Children.Add(said);
            var values = userPresets.First(p => p.Key == name).Value;
            object console, texture;
            values.TryGetValue("Console", out console); values.TryGetValue("Texture", out texture);
            if (pc != null)
            {
                var why = FitOf(console == null ? 0 : Convert.ToInt32(console, Inv), texture == null ? 0 : Convert.ToInt32(texture, Inv));
                if (why != "") { var line = Text(why, 11.5, "Warn", false); line.Margin = new Thickness(0, 3, 0, 0); inner.Children.Add(line); }
            }
            rb.Content = inner;
            rb.Click += delegate { UserPresetApply(name); };
            var menu = new ContextMenu();
            var delete = new MenuItem { Header = "Delete " + name };
            delete.Click += delegate { UserPresetDelete(name); };
            menu.Items.Add(delete);
            rb.ContextMenu = menu;
            holder.Children.Insert(holder.Children.IndexOf(saveRow), rb);
            presetButtons[key] = rb;
        }

        void UserPresetDelete(string name)
        {
            var key = UserKey + name;
            var was = presetButtons[key].IsChecked == true;
            Find<StackPanel>("Presets").Children.Remove(presetButtons[key]);
            presetButtons.Remove(key);
            userPresets.RemoveAll(p => p.Key == name);
            if (was) presetButtons["Custom"].IsChecked = true;
            try { SaveState(); } catch (Exception) { }
        }

        // The row under the presets: a button, then a name to type in its place.
        void UserPresetsRow()
        {
            var holder = Find<StackPanel>("Presets");
            saveRow = new StackPanel { Margin = new Thickness(0, 2, 0, 0) };
            var ask = new Button { Style = (Style)window.FindResource("Ghost"), Content = "Save as preset", Height = 34 };
            var naming = new DockPanel { Visibility = Visibility.Collapsed };
            var nameBox = new TextBox { Style = (Style)window.FindResource("Field"), Height = 34, VerticalContentAlignment = VerticalAlignment.Center, MaxLength = 32 };
            var keep = new Button { Style = (Style)window.FindResource("Ghost"), Content = "Save", Height = 34, Margin = new Thickness(6, 0, 0, 0) };
            DockPanel.SetDock(keep, Dock.Right);
            naming.Children.Add(keep); naming.Children.Add(nameBox);
            Action done = delegate { naming.Visibility = Visibility.Collapsed; ask.Visibility = Visibility.Visible; nameBox.Text = ""; };
            ask.Click += delegate { ask.Visibility = Visibility.Collapsed; naming.Visibility = Visibility.Visible; nameBox.Focus(); };
            Action save = delegate
            {
                var name = nameBox.Text.Trim();
                var note = Find<TextBlock>("Note");
                if (name == "") { done(); return; }
                if (presets.Any(p => string.Equals(p.Title, name, StringComparison.OrdinalIgnoreCase))) { note.Text = "\"" + name + "\" is the name of a preset already: pick another."; note.Foreground = B("Warn"); return; }
                var snap = Snapshot();
                var at = userPresets.FindIndex(p => p.Key == name);
                if (at >= 0)
                {
                    userPresets[at] = new KeyValuePair<string, Dictionary<string, object>>(name, snap);
                    Find<StackPanel>("Presets").Children.Remove(presetButtons[UserKey + name]);
                    presetButtons.Remove(UserKey + name);
                }
                else userPresets.Add(new KeyValuePair<string, Dictionary<string, object>>(name, snap));
                UserPresetButton(name);
                presetButtons[UserKey + name].IsChecked = true;
                try { SaveState(); } catch (Exception) { }
                note.Text = "Saved as \"" + name + "\"."; note.Foreground = B("Faint"); note.ToolTip = note.Text;
                done();
            };
            keep.Click += delegate { save(); };
            nameBox.KeyDown += (s, e) => { if (e.Key == Key.Enter) { e.Handled = true; save(); } else if (e.Key == Key.Escape) { e.Handled = true; done(); } };
            saveRow.Children.Add(ask); saveRow.Children.Add(naming);
            holder.Children.Add(saveRow);
        }

        // Kept with the other choices: a list of { Name, Values }.
        object UserPresetsState()
        {
            return userPresets.Select(p => new Dictionary<string, object> { { "Name", p.Key }, { "Values", p.Value } }).ToList();
        }

        void UserPresetsRead(Dictionary<string, object> have)
        {
            object list;
            if (!have.TryGetValue("UserPresets", out list) || !(list is IEnumerable)) return;
            foreach (var item in (IEnumerable)list)
            {
                var d = item as Dictionary<string, object>;
                if (d == null || !d.ContainsKey("Name") || !(d["Values"] is Dictionary<string, object>)) continue;
                var name = Convert.ToString(d["Name"], Inv).Trim();
                if (name == "" || userPresets.Any(p => p.Key == name)) continue;
                userPresets.Add(new KeyValuePair<string, Dictionary<string, object>>(name, (Dictionary<string, object>)d["Values"]));
                UserPresetButton(name);
            }
        }
    }
}
