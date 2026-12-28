using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;

namespace Janus.Design;

/// <summary>Lists as every page has them: a title over lines with a hairline between.</summary>
public static class Lines
{
    /// <summary>The title of a part of a page, how many in it wait on the person, and what can be done there.</summary>
    public static Grid Title(string title, int waiting = 0, UIElement? action = null)
    {
        var row = Parts.Row(8, 2, Parts.Heading(Parts.Text(title, Face.Section)), Parts.Waiting(waiting), null, action);
        (row.MinHeight, row.Margin) = (28, new(0, 0, 0, 6));
        return row;
    }

    /// <summary>One line: who or what at the start, <paramref name="content"/> in the room there is, a quiet end. With <paramref name="click"/> all of it is a button, named
    /// <paramref name="label"/>.</summary>
    public static FrameworkElement Line(UIElement? lead, UIElement content, UIElement? trail = null, string label = "", Action? click = null)
    {
        var row = Parts.Row(12, 1, lead, content, trail);
        row.Padding = new(8, 10, 8, 10);
        FrameworkElement line = row;
        if (click is not null)
        {
            var button = Parts.Bare(row, label, click);
            button.HorizontalAlignment = HorizontalAlignment.Stretch;
            line = button;
        }
        return new Border { Child = line, BorderBrush = Theme.Line, BorderThickness = new(0, 1, 0, 0) };
    }

    /// <summary>What something is, and a quieter line on it.</summary>
    public static StackPanel Two(string title, string detail) =>
        Parts.Column(1, Parts.Text(title, wrap: true), detail.Length == 0 ? null : Parts.Text(detail, Face.Note, Theme.Faint, wrap: true));
}
