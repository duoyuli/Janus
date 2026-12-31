using Janus.Base;
using Janus.Design;
using Janus.State;
using Janus.Wire;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Automation.Peers;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Media;

namespace Janus.Steward;

/// <summary>What the steward's page and its settings are put together from.</summary>
internal static class StewardParts
{
    private const string Pattern = "1101111011101011101111011";

    /// <summary>Its face: always these squares, in the grey of what is not a person.</summary>
    public static Grid Face(double size = 20)
    {
        var (unit, squares) = (size / 9, new GeometryGroup());
        for (var i = 0; i < Pattern.Length; i++)
            if (Pattern[i] == '1') squares.Children.Add(new RectangleGeometry { Rect = new(unit * (2 + i % 5), unit * (2 + i / 5), unit * 1.02, unit * 1.02) });
        var face = new Grid
        {
            Width = size, Height = size, HorizontalAlignment = HorizontalAlignment.Left, VerticalAlignment = VerticalAlignment.Center,
            Children = { new Border { Background = Hue.Grey.Brush(), Opacity = 0.24, CornerRadius = new(size * 0.22) }, new Microsoft.UI.Xaml.Shapes.Path { Data = squares, Fill = Hue.Grey.Brush() } },
        };
        AutomationProperties.SetAccessibilityView(face, AccessibilityView.Raw);
        return face;
    }

    /// <summary>A tab's list at the left, and what is picked in it beside that.</summary>
    public static Grid Beside(FrameworkElement list, FrameworkElement page)
    {
        Grid.SetColumn(page, 1);
        list.VerticalAlignment = VerticalAlignment.Top;
        var both = new Grid { ColumnDefinitions = { new(), new() }, Children = { list, page } };
        Fold(both, away: false);
        return both;
    }

    /// <summary>Give the page of <paramref name="both"/> all the room while its list is <paramref name="away"/>.</summary>
    public static void Fold(Grid both, bool away)
    {
        both.Children[0].Visibility = away ? Visibility.Collapsed : Visibility.Visible;
        (both.ColumnSpacing, both.ColumnDefinitions[0].Width) = (away ? 0 : 18, new(away ? 0 : 184));
    }

    /// <summary>A line of such a list (<paramref name="on"/>: the one shown).</summary>
    public static Button Entry(Grid line, string label, bool on, Action click, double height)
    {
        var button = Parts.Entry(line, label, on, click);
        (line.Padding, line.MinHeight) = (new(8, 0, 8, 0), height);
        return button;
    }

    /// <summary>A quiet mark under a message, with a line round it: something it noted, where it looked.</summary>
    public static Border Mark(UIElement content, string help = "")
    {
        var mark = new Border { Child = content, BorderBrush = Theme.Line2, BorderThickness = new(1), CornerRadius = Radius.Control, Padding = new(10, 3, 10, 4) };
        if (help.Length > 0) ToolTipService.SetToolTip(mark, help);
        return mark;
    }

    /// <summary>A click in the text that asks the server: it takes no other until that is done.</summary>
    /// <param name="name">What it is called where <paramref name="words"/> alone do not say what of.</param>
    public static Button Link(string words, string name, Func<Task> run)
    {
        Button button = null!;
        button = Parts.Named(Parts.Link(words, () => _ = Once(button, run)), name);
        button.VerticalAlignment = VerticalAlignment.Center;
        return button;
    }

    /// <summary>A page of the wiki named somewhere, which opens it.</summary>
    public static Button Page(WikiStore wiki, WikiLink page)
    {
        var link = Parts.Link(page.Title, () => _ = wiki.Open(page.Page));
        link.VerticalAlignment = VerticalAlignment.Center;
        ToolTipService.SetToolTip(link, L.Text("打开 Wiki 里的这一页"));
        return link;
    }

    /// <summary>A box to tick, beside what <paramref name="name"/> says; <paramref name="turned"/> is told each time the person turns it, and answers whether that was taken: else it goes back.</summary>
    public static CheckBox Box(string name, bool on, Func<bool, Task<bool>> turned)
    {
        var box = Parts.Named(new CheckBox { IsChecked = on, MinWidth = 0, MinHeight = 0, Padding = new(0), VerticalAlignment = VerticalAlignment.Top }, name);
        var back = false;
        async void Turned(bool to)
        {
            if (back) return;
            var taken = turned(to);
            // One answered at once keeps the keyboard, which a box that takes nothing would lose.
            if (!taken.IsCompleted) box.IsEnabled = false;
            if (!await taken)
            {
                back = true;
                box.IsChecked = !to;
                back = false;
            }
            box.IsEnabled = true;
        }
        // Not Click: a screen reader turns it without one.
        box.Checked += (_, _) => Turned(true);
        box.Unchecked += (_, _) => Turned(false);
        return box;
    }

    /// <summary>The same for what is only noted in the app.</summary>
    public static CheckBox Box(string name, bool on, Action<bool> turned) => Box(name, on, to =>
    {
        turned(to);
        return Task.FromResult(true);
    });

    /// <summary>Do <paramref name="run"/>; <paramref name="button"/> takes no click meanwhile.</summary>
    public static async Task Once(Button button, Func<Task> run)
    {
        button.IsEnabled = false;
        try { await run(); }
        finally { button.IsEnabled = true; }
    }

    /// <summary>Words the person can select.</summary>
    public static TextBlock Readable(string text, Face? face = null, Brush? color = null)
    {
        var words = Parts.Text(text, face, color, wrap: true);
        words.IsTextSelectionEnabled = true;
        return words;
    }

    /// <summary>Struck through: it was undone.</summary>
    public static TextBlock Struck(TextBlock text)
    {
        (text.TextDecorations, text.Foreground) = (Windows.UI.Text.TextDecorations.Strikethrough, Theme.Faint);
        return text;
    }
}
