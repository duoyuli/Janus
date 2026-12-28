using Janus.Base;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Controls.Primitives;
using Microsoft.UI.Xaml.Documents;
using Microsoft.UI.Xaml.Media;

namespace Janus.Design;

/// <summary>The lines of what is on screen, as they were laid out.</summary>
public static class TextLines
{
    /// <summary>Each line of the words in <paramref name="of"/>, and each control as one, by its top and bottom seen from <paramref name="from"/>, from the top on.
    /// Those that begin at <paramref name="until"/> or lower are left out: an edit can be thousands.</summary>
    public static List<(double Top, double Bottom)> In(UIElement of, UIElement from, double until)
    {
        List<(double Top, double Bottom)> found = [];
        Look(of);
        return [.. found.OrderBy(l => l.Top)];

        void Look(DependencyObject at)
        {
            if (at is FrameworkElement { Visibility: Visibility.Visible, ActualHeight: > 0 } shown)
            {
                var top = shown.TransformToVisual(from).TransformPoint(default).Y;
                if (top >= until) return;
                if (shown is TextBlock words)
                {
                    foreach (var (first, last) in Of(words, until - top)) found.Add((top + first, top + last));
                    return;
                }
                if (shown is ButtonBase or TextBox or ToggleSwitch or Selector)
                {
                    found.Add((top, top + shown.ActualHeight));
                    return;
                }
            }
            for (var i = 0; i < VisualTreeHelper.GetChildrenCount(at); i++) Look(VisualTreeHelper.GetChild(at, i));
        }
    }

    /// <summary>The lines of <paramref name="words"/>. It does not say how it broke them: its characters say where they stand.</summary>
    private static List<(double Top, double Bottom)> Of(TextBlock words, double until)
    {
        List<(double Top, double Bottom)> lines = [];
        for (var i = 0; words.ContentStart.GetPositionAtOffset(i, LogicalDirection.Forward) is { } at; i++)
        {
            var r = at.GetCharacterRect(LogicalDirection.Forward);
            if (r.Height <= 0) continue;
            if (r.Top >= until) break;
            if (lines.Count == 0 || r.Top > lines[^1].Bottom - r.Height / 2) lines.Add((r.Top, r.Bottom));
            else lines[^1] = (Math.Min(lines[^1].Top, r.Top), Math.Max(lines[^1].Bottom, r.Bottom));
        }
        return WholeLines.Apart(lines);
    }
}
