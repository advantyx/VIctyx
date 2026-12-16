// VIctyx launcher: the window's size. It opens at its default size, or at the size it had when it was last
// closed, never larger than the screen's work area. It can be resized from its edges. With "Scale the
// launcher with its window" (Files) everything in it grows and shrinks with the window; without it a larger
// window only gives the pages more room.

using System;
using System.Collections.Generic;
using System.Globalization;
using System.Windows;
using System.Windows.Media;

namespace VIctyx
{
    partial class Launcher
    {
        // The size the layout is drawn for, the shadow's margin included; at this size the scale is 1.
        const double DefaultWidth = 1180, DefaultHeight = 880;
        // The smallest it goes, and how far the scale may go each way.
        const double LeastWidth = 900, LeastHeight = 680, LeastScale = 0.75, MostScale = 2.0;

        // The size read from the saved choices, applied once the window exists.
        string savedSize;

        static double Scale(double width, double height)
        {
            var s = Math.Min(width / DefaultWidth, height / DefaultHeight);
            return Math.Max(LeastScale, Math.Min(MostScale, s));
        }

        // (Width and height, kept to what fits on the screen: a size saved on a larger screen shrinks to it.)
        static Size Fit(double width, double height, Rect work)
        {
            var w = Math.Max(Math.Min(LeastWidth, work.Width), Math.Min(width, work.Width));
            var h = Math.Max(Math.Min(LeastHeight, work.Height), Math.Min(height, work.Height));
            return new Size(w, h);
        }

        static bool ParseSize(string text, out double width, out double height)
        {
            width = height = 0;
            if (string.IsNullOrEmpty(text)) return false;
            var parts = text.Split('x');
            return parts.Length == 2
                && double.TryParse(parts[0], NumberStyles.Float, CultureInfo.InvariantCulture, out width)
                && double.TryParse(parts[1], NumberStyles.Float, CultureInfo.InvariantCulture, out height)
                && width > 0 && height > 0;
        }

        void WindowSizeBegin()
        {
            var work = SystemParameters.WorkArea;
            double w, h;
            if (!ParseSize(savedSize, out w, out h)) { w = DefaultWidth; h = DefaultHeight; }
            var size = Fit(w, h, work);
            window.MinWidth = Math.Min(LeastWidth, work.Width);
            window.MinHeight = Math.Min(LeastHeight, work.Height);
            window.MaxWidth = work.Width;
            window.MaxHeight = work.Height;
            window.Width = size.Width;
            window.Height = size.Height;
            window.SizeChanged += delegate { WindowScale(); };
            WindowScale();
        }

        void WindowScale()
        {
            var content = window.Content as FrameworkElement;
            if (content == null) return;
            var s = On("ScaleWindow") ? Scale(window.ActualWidth > 0 ? window.ActualWidth : window.Width, window.ActualHeight > 0 ? window.ActualHeight : window.Height) : 1.0;
            var now = content.LayoutTransform as ScaleTransform;
            if (now != null && Math.Abs(now.ScaleX - s) < 0.001) return;
            content.LayoutTransform = s == 1.0 ? Transform.Identity : new ScaleTransform(s, s);
        }

        void WindowSizeSave(Dictionary<string, object> st)
        {
            if (window.WindowState != WindowState.Normal || window.ActualWidth <= 0) return;
            st["WindowSize"] = window.ActualWidth.ToString("0", CultureInfo.InvariantCulture) + "x" + window.ActualHeight.ToString("0", CultureInfo.InvariantCulture);
        }
    }
}
