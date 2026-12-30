using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Automation.Peers;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Media;
using Microsoft.UI.Xaml.Shapes;

namespace Janus.Design;

/// <summary>The symbol of a line the server names one for. It names them as Apple's symbols are called; here each is a glyph of Windows' own font.</summary>
public static class Marks
{
    private static readonly Dictionary<string, Icon> Glyphs = new()
    {
        ["arrowshape.turn.up.right"] = Icon.Told, ["arrowshape.turn.up.left"] = Icon.Reply, ["stop.circle"] = Icon.Stop, ["xmark.circle"] = Icon.Blocked, ["play"] = Icon.Play,
        ["arrow.up.right"] = Icon.Send, ["arrow.counterclockwise"] = Icon.Again, ["pencil"] = Icon.Write, ["hand.raised"] = Icon.Refused, ["exclamationmark.bubble"] = Icon.Remark,
        ["arrow.uturn.backward"] = Icon.Undo, ["text.bubble"] = Icon.Message, ["exclamationmark.triangle"] = Icon.Warning, ["eye"] = Icon.View, ["hourglass"] = Icon.Clock,
        ["questionmark.bubble"] = Icon.Help, ["tray.and.arrow.up"] = Icon.HandIn, ["doc.richtext"] = Icon.Files, ["sparkle"] = Icon.Idea,
    };

    /// <summary>In a box as wide for all of them, so what follows stands in one column. One this app does not know is a dot.</summary>
    public static FrameworkElement Of(string name, Brush color, double size = 12)
    {
        FrameworkElement mark = name == "arrow.triangle.merge" ? Parts.Branch()
            : Glyphs.TryGetValue(name, out var icon) ? Parts.Symbol(icon, size, color) : new Ellipse { Width = 4, Height = 4, Fill = color };
        (mark.HorizontalAlignment, mark.VerticalAlignment) = (HorizontalAlignment.Center, VerticalAlignment.Center);
        var box = new Border { Child = mark, Width = size + 4, MinHeight = size + 4 };
        AutomationProperties.SetAccessibilityView(box, AccessibilityView.Raw);
        return box;
    }
}
