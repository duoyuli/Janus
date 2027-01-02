using Janus.Base;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Controls;
using Windows.Foundation;

namespace Janus.Design;

// What every page of the settings is made of, the steward's too: the page with its bar, a part of one, a row (`JanusDesign/SettingsPage.swift`). Everything on a page
// starts on one line, titles and what is under them alike; a title is told apart by its size and the room over it.
public static partial class Parts
{
    /// <summary>One page: its bar with the title and what goes at its end, and the page under it, no wider than <paramref name="width"/>.</summary>
    /// <param name="from">What it is a part of, ahead of the title (<see cref="Crumb"/>).</param>
    public static Grid Page(string title, UIElement content, UIElement? trail = null, double width = 720, UIElement? from = null)
    {
        var name = Heading(Text(title, Face.Strong));
        var bar = Row(12, 0, from is null ? name : Row(6, 1, from, name), trail);
        (bar.MinHeight, bar.Padding) = (48, new(20, 0, 16, 0));
        var inside = new Border { Child = content, Padding = new(30, 20, 30, 50) };
        var scroll = new ScrollViewer { Content = Middle(inside, width + 60), HorizontalScrollBarVisibility = ScrollBarVisibility.Disabled };
        var page = new Grid();
        page.RowDefinitions.Add(new() { Height = GridLength.Auto });
        page.RowDefinitions.Add(new());
        Grid.SetRow(scroll, 1);
        page.Children.Add(bar);
        page.Children.Add(scroll);
        return page;
    }

    /// <summary>The page this one is a part of: a click goes there.</summary>
    public static StackPanel Crumb(string title, Action open) 
    {
        var name = Bare(Text(title, color: Theme.Dim), title, open);
        // A long one leaves the title after it its room.
        name.MaxWidth = 240;
        return Line(6, name, Text("/", color: Theme.Faint));
    }

    /// <summary>A part of a page: its title with how many things are in it and its own actions; what it is about; then its rows. The first has no room over it.</summary>
    public static StackPanel Block(string title, UIElement content, int? count = null, string note = "", bool first = false, UIElement? actions = null)
    {
        var head = Row(8, 2, Heading(Text(title, Face.PaneTitle)), count is { } n ? Text($"{n}", Face.Note, Theme.Faint) : null, new Border(), actions);
        head.MinHeight = 30;
        var block = Column(0, head, note.Length == 0 ? null : Intro(note), content);
        if (!first) block.Margin = new(0, 44, 0, 0);
        return block;
    }

    /// <summary>A <see cref="Block"/> that folds; <paramref name="inside"/> is made when it opens.</summary>
    public static StackPanel FoldingBlock(string title, bool open, Action<bool> turned, Func<UIElement> inside, int? count = null, string note = "", bool first = false)
    {
        var block = Fold(() => Line(8, Heading(Text(title, Face.PaneTitle)), count is { } n ? Text($"{n}", Face.Note, Theme.Faint) : null), title, open, turned,
            () => new Border { Child = Column(0, note.Length == 0 ? null : Intro(note), inside()), Margin = new(-15, 0, 0, 0) });
        if (!first) block.Margin = new(0, 44, 0, 0);
        return block;
    }

    /// <summary>What a page or a part of it is about, over its rows.</summary>
    public static TextBlock Intro(string text)
    {
        var intro = Text(text, color: Theme.Dim, wrap: true);
        intro.Margin = new(0, 3, 0, 8);
        return intro;
    }

    /// <summary>What a list with nothing in it says.</summary>
    public static TextBlock Empty(string text)
    {
        var empty = Text(text, color: Theme.Faint, wrap: true);
        empty.Margin = new(0, 13, 0, 13);
        return empty;
    }

    /// <summary>One setting: what it is, a quieter line on it, and its control at the end, over a hairline unless it is the <paramref name="last"/> of its part.</summary>
    public static Border Setting(string title, string detail, UIElement? control, bool mono = false, bool last = false)
    {
        var name = Text(title, mono ? Face.MonoText : null, wrap: true);
        var words = Column(1, name, detail.Length == 0 ? null : Text(detail, Face.Note, Theme.Faint, wrap: true));
        (words.MaxWidth, words.HorizontalAlignment, words.VerticalAlignment) = (520, HorizontalAlignment.Left, VerticalAlignment.Center);
        if (control is FrameworkElement at) at.VerticalAlignment = VerticalAlignment.Center;
        return Lined(Row(20, 0, words, control), last);
    }

    /// <summary>The room and the hairline of one row of a page; the <paramref name="last"/> of a part has none.</summary>
    public static Border Lined(UIElement row, bool last = false) => new() { Child = row, Padding = new(0, 13, 0, 13), BorderBrush = Theme.Line, BorderThickness = new(0, 0, 0, last ? 0 : 1) };

    /// <summary>A row that leads somewhere, a button as wide as the page: what it is, a quieter line on it, and <paramref name="arrow"/> at its end. Its ground reaches past the page's line on both sides, so that the words are on it.</summary>
    public static Border Way(string title, string detail, Action click, FontIcon? arrow = null, bool last = false)
    {
        var line = Row(20, 0, Column(1, Text(title, wrap: true), Text(detail, Face.Note, Theme.Faint, wrap: true)), arrow ?? Symbol(Icon.ChevronRight, 12, Theme.Faint));
        line.Padding = new(8, 13, 8, 13);
        var button = Bare(line, title, click);
        (button.HorizontalAlignment, button.Margin) = (HorizontalAlignment.Stretch, new(-8, 0, -8, 0));
        AutomationProperties.SetHelpText(button, detail);
        return new() { Child = button, BorderBrush = Theme.Line, BorderThickness = new(0, 0, 0, last ? 0 : 1) };
    }

    /// <summary>What unfolds under a row, or things of a form that belong together.</summary>
    public static Border Inset(UIElement content) => new() { Child = content, Padding = new(12), Background = Theme.Up, BorderBrush = Theme.Edge, BorderThickness = new(1), CornerRadius = Radius.Field };

    /// <summary>Facts about a thing: what each is at the start, in one column, and the fact beside it. One without a value is left out.</summary>
    public static Grid Facts(params ReadOnlySpan<(string Label, UIElement? Value)> facts)
    {
        var grid = new Grid { ColumnSpacing = 14, RowSpacing = 7 };
        grid.ColumnDefinitions.Add(new() { Width = new(92) });
        grid.ColumnDefinitions.Add(new());
        foreach (var (label, value) in facts)
        {
            if (value is null) continue;
            var name = Text(label, color: Theme.Faint, wrap: true);
            name.VerticalAlignment = VerticalAlignment.Top;
            var row = grid.RowDefinitions.Count;
            grid.RowDefinitions.Add(new() { Height = GridLength.Auto });
            foreach (var (part, column) in new[] { (name, 0), ((FrameworkElement)value, 1) })
            {
                Grid.SetRow(part, row);
                Grid.SetColumn(part, column);
                grid.Children.Add(part);
            }
        }
        return grid;
    }

    /// <summary>One field of a form: its label over it, something that belongs to the label at the end of that line, and a hint under it.</summary>
    public static StackPanel FormField(string label, UIElement field, string hint = "", UIElement? accessory = null) =>
        Column(5, Row(8, 0, Text(label, Face.NoteStrong), accessory), field, hint.Length == 0 ? null : Text(hint, Face.Fine, Theme.Dim, wrap: true));

    /// <summary>A word on a ground of its own: a state, a kind.</summary>
    public static Border Tag(string words, Tone tone = Tone.Gray) => new()
    {
        Child = Text(words, Face.Fine, tone == Tone.Gray ? Theme.Dim : tone.Brush()), Background = Theme.Up2, CornerRadius = Radius.Chip, Padding = new(6, 1, 6, 2), VerticalAlignment = VerticalAlignment.Center,
    };

    /// <summary>A button at work: it takes no click, and says what it does meanwhile.</summary>
    public static void Work(Button button, bool busy, string words)
    {
        (button.IsEnabled, button.Content) = (!busy, words);
        AutomationProperties.SetItemStatus(button, busy ? words : "");
    }
}

/// <summary>A list beside what is chosen in it; the list goes over it when the page is too narrow for both.</summary>
public sealed partial class MasterDetail : Panel
{
    private const double Spacing = 34;
    /// <summary>As wide as their words are large.</summary>
    private static double Side => 210 * Face.Grown;
    private static double MinDetail => 380 * Face.Grown;

    public MasterDetail(UIElement list, UIElement detail)
    {
        Children.Add(list);
        Children.Add(detail);
    }

    private static bool Wide(double width) => width >= Side + Spacing + MinDetail;

    protected override Size MeasureOverride(Size availableSize)
    {
        var (width, wide) = (availableSize.Width, Wide(availableSize.Width));
        Children[0].Measure(new(wide ? Side : width, double.PositiveInfinity));
        Children[1].Measure(new(wide ? width - Side - Spacing : width, double.PositiveInfinity));
        var (list, detail) = (Children[0].DesiredSize.Height, Children[1].DesiredSize.Height);
        return new(double.IsInfinity(width) ? Side + Spacing + MinDetail : width, wide ? Math.Max(list, detail) : list + Spacing + detail);
    }

    protected override Size ArrangeOverride(Size finalSize)
    {
        var (list, detail) = (Children[0], Children[1]);
        if (Wide(finalSize.Width))
        {
            list.Arrange(new(0, 0, Side, finalSize.Height));
            detail.Arrange(new(Side + Spacing, 0, finalSize.Width - Side - Spacing, finalSize.Height));
        }
        else
        {
            list.Arrange(new(0, 0, finalSize.Width, list.DesiredSize.Height));
            detail.Arrange(new(0, list.DesiredSize.Height + Spacing, finalSize.Width, detail.DesiredSize.Height));
        }
        return finalSize;
    }
}
