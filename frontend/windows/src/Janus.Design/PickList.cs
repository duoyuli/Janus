using Janus.Base;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Controls;

namespace Janus.Design;

/// <summary>What a list to pick from is made of, in a <see cref="Popover"/>.</summary>
public static class PickList
{
    /// <summary>One to pick: what leads it, its name over a quieter line, a tick on the one picked.</summary>
    /// <param name="place">The quieter line is a path.</param>
    public static Button Row(string title, string detail, bool on, bool enabled, FrameworkElement? lead, Action click, bool place = false)
    {
        var words = Parts.Column(0, Parts.Text(title), detail.Length == 0 ? null : place ? new PathLine(detail, Face.Note, Theme.Faint) : Parts.Text(detail, Face.Note, Theme.Faint));
        words.VerticalAlignment = VerticalAlignment.Center;
        var tick = Parts.Symbol(Icon.Check, 12, Theme.Ink);
        tick.Opacity = on ? 1 : 0;
        var row = Parts.Row(10, 1, lead, words, tick);
        (row.Padding, row.MinHeight) = (new(9, 5, 9, 6), 34);
        var button = Parts.Bare(row, title, click);
        (button.HorizontalAlignment, button.IsEnabled) = (HorizontalAlignment.Stretch, enabled);
        if (!enabled) row.Opacity = 0.55;
        if (detail.Length > 0)
        {
            ToolTipService.SetToolTip(button, detail);
            AutomationProperties.SetHelpText(button, detail);
        }
        if (on) AutomationProperties.SetItemStatus(button, L.Text("已选中"));
        return button;
    }

    /// <summary>The heading of a part of the list.</summary>
    public static TextBlock Section(string title)
    {
        var heading = Parts.Heading(Parts.Text(title, Face.Note, Theme.Faint));
        heading.Margin = new(9, 9, 9, 3);
        return heading;
    }

    public static Border Divider() => new() { Height = 1, Background = Theme.Line, Margin = new(4, 6, 4, 6) };
}
