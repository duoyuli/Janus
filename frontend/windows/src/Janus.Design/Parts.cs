using Janus.Base;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Automation.Peers;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Media;
using Microsoft.UI.Xaml.Shapes;

namespace Janus.Design;

/// <summary>The glyphs of Windows' own symbol font the app uses.</summary>
public enum Icon
{
    Plus = 0xE710, Close = 0xE711, More = 0xE712, Settings = 0xE713, Send = 0xE74A, Stop = 0xE71A, Inbox = 0xE715, Clock = 0xE823, Filter = 0xE71C, Folder = 0xE8B7,
    ChevronDown = 0xE70D, ChevronRight = 0xE76C, ChevronUp = 0xE70E, Warning = 0xE7BA, Copy = 0xE8C8, Check = 0xE73E, Steward = 0xE7EE, Person = 0xE77B, ArrowDown = 0xE74B,
    ChevronLeft = 0xE76B, Info = 0xE946, Terminal = 0xE756, People = 0xE716, Library = 0xE8F1, Chart = 0xE9D9, Blocked = 0xEA39, Help = 0xE897, Attach = 0xE723,
    Fill = 0xE740, Restore = 0xE73F, Changes = 0xE8AB, Plan = 0xE9D5, Files = 0xE8A5, Pause = 0xE769, Play = 0xE768, Again = 0xE72C, Write = 0xE70F, Tool = 0xE90F,
    Into = 0xE751, NewWindow = 0xE8A7, Phone = 0xE8EA, Panel = 0xE90D,
    Told = 0xEE35, Reply = 0xE97A, Refused = 0xECE4, Remark = 0xED15, Undo = 0xE7A7, Message = 0xE8BD, View = 0xE890, HandIn = 0xE898, Idea = 0xEA80,
    Link = 0xE71B, NewFolder = 0xE8F4, MoveTo = 0xE8DE, Trash = 0xE74D, Lock = 0xE72E,
}

/// <summary>The small things pages are made of, each with the look and the name for assistive technology that it has everywhere.</summary>
public static partial class Parts
{
    public static TextBlock Text(string text, Face? type = null, Brush? color = null, bool wrap = false)
    {
        type ??= Face.Text;
        return new()
        {
            Text = text, FontSize = type.Size, FontWeight = type.Weight, FontFamily = type.Family, Foreground = color ?? Theme.Ink,
            TextWrapping = wrap ? TextWrapping.Wrap : TextWrapping.NoWrap, TextTrimming = wrap ? TextTrimming.None : TextTrimming.CharacterEllipsis,
            VerticalAlignment = VerticalAlignment.Center,
        };
    }

    /// <summary>Words between others in a line: a space at an end is room, which a text by itself does not take.</summary>
    public static TextBlock Between(string words, Face type, Brush color, bool wrap = false)
    {
        var said = Text(words.Trim(), type, color, wrap);
        said.Margin = new(words.StartsWith(' ') ? 4 : 0, 0, said.Text.Length > 0 && words.EndsWith(' ') ? 4 : 0, 0);
        return said;
    }

    public static FontIcon Symbol(Icon icon, double size = 14, Brush? color = null) =>
        new() { Glyph = ((char)icon).ToString(), FontSize = size, FontFamily = Face.Symbols, Foreground = color ?? Theme.Dim };

    /// <summary>A branch of a repository. Drawn: not every Windows has it in its symbol font.</summary>
    public static Canvas Branch()
    {
        var mark = new Canvas { Width = 12, Height = 12, VerticalAlignment = VerticalAlignment.Center };
        void Dot(double x, double y)
        {
            var dot = new Ellipse { Width = 4, Height = 4, Stroke = Theme.Dim, StrokeThickness = 1.2 };
            Canvas.SetLeft(dot, x - 2);
            Canvas.SetTop(dot, y - 2);
            mark.Children.Add(dot);
        }
        foreach (var way in new PointCollection[] { [new(3, 4.4), new(3, 7.6)], [new(9, 5.4), new(9, 6.4), new(3, 6.4)] })
            mark.Children.Add(new Polyline { Points = way, Stroke = Theme.Dim, StrokeThickness = 1.2 });
        Dot(3, 2.4);
        Dot(9, 3.4);
        Dot(3, 9.6);
        AutomationProperties.SetAccessibilityView(mark, AccessibilityView.Raw);
        return mark;
    }

    /// <summary>Put <paramref name="shown"/> into <paramref name="place"/>. What is there already stays: put in again, it goes out first, and all of it is laid out anew, at first
    /// without a width, and who writes in it loses the keyboard.</summary>
    public static void Put(Border place, UIElement? shown)
    {
        if (!ReferenceEquals(place.Child, shown)) place.Child = shown;
    }

    public static StackPanel Column(double spacing, params ReadOnlySpan<UIElement?> parts) => Stack(Orientation.Vertical, spacing, parts);
    public static StackPanel Line(double spacing, params ReadOnlySpan<UIElement?> parts) => Stack(Orientation.Horizontal, spacing, parts);

    private static StackPanel Stack(Orientation way, double spacing, ReadOnlySpan<UIElement?> parts)
    {
        var stack = new StackPanel { Orientation = way, Spacing = spacing };
        foreach (var part in parts)
            if (part is not null) stack.Children.Add(part);
        return stack;
    }

    /// <summary>What scrolls down a page: <paramref name="column"/>, no wider than <paramref name="width"/> and in the middle of the room.</summary>
    /// <remarks>A ScrollViewer places its content by the width the content asks for. A column with a MaxWidth of its own that asks for less than it is given stands too far to
    /// the right and is cut off; a panel as wide as the room has none, and places the column as it is drawn.</remarks>
    public static Grid Middle(FrameworkElement column, double width)
    {
        column.MaxWidth = width;
        return new() { Children = { column } };
    }

    /// <summary>A row whose part <paramref name="wide"/> takes the room the others leave.</summary>
    public static Grid Row(double spacing, int wide, params ReadOnlySpan<UIElement?> parts)
    {
        var row = new Grid { ColumnSpacing = spacing };
        for (var i = 0; i < parts.Length; i++)
        {
            // One that is not there takes no space either, unless it is the one that keeps the others apart.
            if (parts[i] is null && i != wide) continue;
            if (parts[i] is { } part)
            {
                Grid.SetColumn((FrameworkElement)part, row.ColumnDefinitions.Count);
                row.Children.Add(part);
            }
            row.ColumnDefinitions.Add(new() { Width = i == wide ? new(1, GridUnitType.Star) : GridLength.Auto });
        }
        return row;
    }

    /// <summary>A button that is only its content until the pointer is on it: a row, a symbol.</summary>
    public static Button Bare(UIElement content, string label, Action click)
    {
        var button = new Button
        {
            Content = content, Padding = new(0), MinWidth = 0, MinHeight = 0, CornerRadius = Radius.Control, HorizontalContentAlignment = HorizontalAlignment.Stretch,
            VerticalContentAlignment = VerticalAlignment.Center,
        };
        Paint(button, Theme.Clear, Theme.Over, Theme.Pressed, Theme.Ink, Theme.Clear);
        button.Resources["ButtonBackgroundDisabled"] = Theme.Clear;
        Named(button, label);
        button.Click += (_, _) => click();
        return button;
    }

    public static Button Symbol(Icon icon, string label, Action click, Brush? color = null, double size = 14)
    {
        var button = Bare(Symbol(icon, size, color), label, click);
        button.Width = button.Height = 28;
        button.HorizontalContentAlignment = HorizontalAlignment.Center;
        ToolTipService.SetToolTip(button, label);
        return button;
    }

    /// <summary><paramref name="help"/> shows over <paramref name="control"/> and is read out with it. A control that is off shows no tip of its own, so the tip is on
    /// what holds it.</summary>
    public static UIElement Helped(Control control, string help)
    {
        if (help.Length == 0) return control;
        AutomationProperties.SetHelpText(control, help);
        var holder = new Border { Child = control, Background = Theme.Clear };
        ToolTipService.SetToolTip(holder, help);
        return holder;
    }

    /// <summary>The main action of a page.</summary>
    public static Button Primary(string label, Action click)
    {
        var button = Labelled(label, click);
        Paint(button, Theme.Accent, Theme.AccentOver, Theme.AccentOver, Theme.OnAccent, Theme.Clear);
        return button;
    }

    /// <summary>Any other.</summary>
    public static Button Plain(string label, Action click)
    {
        var button = Labelled(label, click);
        Paint(button, Theme.Up, Theme.Up2, Theme.Up2, Theme.Ink, Theme.Line2);
        return button;
    }

    /// <summary>One that removes something: red, and asks first through its own action.</summary>
    public static Button Danger(string label, Action click)
    {
        var button = Labelled(label, click);
        Paint(button, Theme.Up, Theme.Up2, Theme.Up2, Theme.Del, Theme.Line2);
        return button;
    }

    private static Button Labelled(string label, Action click)
    {
        var button = new Button { Content = label, FontSize = Face.Text.Size, FontFamily = Face.Sans, CornerRadius = Radius.Control, Padding = new(12, 5, 12, 6) };
        Named(button, label);
        button.Click += (_, _) => click();
        return button;
    }

    /// <summary>What the control's own template takes its colors from, given to this one.</summary>
    public static void Paint(Button button, Brush ground, Brush over, Brush pressed, Brush text, Brush line)
    {
        var r = button.Resources;
        (r["ButtonBackground"], r["ButtonBackgroundPointerOver"], r["ButtonBackgroundPressed"]) = (ground, over, pressed);
        (r["ButtonForeground"], r["ButtonForegroundPointerOver"], r["ButtonForegroundPressed"]) = (text, text, text);
        (r["ButtonBorderBrush"], r["ButtonBorderBrushPointerOver"], r["ButtonBorderBrushPressed"], r["ButtonBorderBrushDisabled"]) = (line, line, line, Theme.Clear);
        (button.Background, button.Foreground, button.BorderBrush) = (ground, text, line);
    }

    /// <summary>A page's own surface.</summary>
    public static Border Pane() => new() { Background = Theme.Pane, CornerRadius = Radius.Pane, Margin = new(0, 0, 8, 8), BorderBrush = Theme.Line, BorderThickness = new(1) };

    /// <summary>A line of the window's side that opens a page (<paramref name="on"/>: the one shown), its words <paramref name="inset"/> further in.</summary>
    public static Button Entry(Grid line, string title, bool on, Action click, double inset = 0)
    {
        (line.Padding, line.MinHeight, line.CornerRadius) = (new(9 + inset, 0, 8, 0), 32, Radius.Control);
        if (on) line.Background = Theme.Picked;
        var button = Bare(line, title, click);
        button.HorizontalAlignment = HorizontalAlignment.Stretch;
        if (on) AutomationProperties.SetItemStatus(button, L.Text("当前页面"));
        return button;
    }

    /// <summary>How many things there wait on the person; null for none.</summary>
    public static TextBlock? Waiting(int count) => count == 0 ? null : Named(Text($"{count}", Face.FineStrong, Theme.You), L.Text($"{count} 件待处理"));

    /// <summary>The name <paramref name="element"/> goes by for assistive technology, and for a test that clicks it.</summary>
    public static T Named<T>(T element, string label) where T : DependencyObject
    {
        AutomationProperties.SetName(element, label);
        return element;
    }

    public static T Heading<T>(T element) where T : DependencyObject
    {
        AutomationProperties.SetHeadingLevel(element, AutomationHeadingLevel.Level2);
        return element;
    }

    /// <summary>Who is on something, as up to four small squares in their colors: the mark of a row of the sidebar. They step back once it is quiet.</summary>
    public static FrameworkElement People(IReadOnlyList<Person> people, bool lit)
    {
        var side = people.Count == 1 ? 9.0 : 6.0;
        var squares = new Grid { Width = 16, Height = 16, Opacity = lit ? 1 : 0.5, RowSpacing = 2, ColumnSpacing = 2 };
        var block = new Grid { HorizontalAlignment = HorizontalAlignment.Center, VerticalAlignment = VerticalAlignment.Center, RowSpacing = 2, ColumnSpacing = 2 };
        for (var i = 0; i < 2; i++)
        {
            block.RowDefinitions.Add(new() { Height = GridLength.Auto });
            block.ColumnDefinitions.Add(new() { Width = GridLength.Auto });
        }
        for (var i = 0; i < Math.Min(people.Count, 4); i++)
        {
            var dot = new Rectangle { Width = side, Height = side, RadiusX = 1.5, RadiusY = 1.5, Fill = people[i].Hue.Brush() };
            Grid.SetRow(dot, i / 2);
            Grid.SetColumn(dot, i % 2);
            block.Children.Add(dot);
        }
        squares.Children.Add(block);
        AutomationProperties.SetAccessibilityView(squares, AccessibilityView.Raw);
        return squares;
    }

    /// <summary>A choice: what is chosen, and a menu of the others.</summary>
    public static DropDownButton Choice(string shown, string label, IEnumerable<MenuFlyoutItemBase> menu, Face? face = null)
    {
        var words = Text(shown, face ?? Face.Note);
        words.MaxWidth = 320;
        return Named(new DropDownButton { Content = words, Flyout = Menu(menu), Padding = new(8, 3, 8, 4), CornerRadius = Radius.Control, Background = Theme.Clear, BorderBrush = Theme.Line2 }, label);
    }

    public static MenuFlyout Menu(IEnumerable<MenuFlyoutItemBase> of)
    {
        var menu = new MenuFlyout();
        foreach (var item in of) menu.Items.Add(item);
        return menu;
    }

    /// <summary>A line of a menu of which one is chosen. The mark says what is so (<paramref name="on"/>), not what was clicked, which may not be kept: what follows from a click makes the menu anew.</summary>
    public static MenuFlyoutItem Pick(string words, bool on, Action pick)
    {
        // Windows leaves one mark to all the lines of one group, in whatever menu they are: each is a group of its own.
        var item = new RadioMenuFlyoutItem { Text = words, GroupName = Guid.NewGuid().ToString(), IsChecked = on };
        item.Click += (_, _) =>
        {
            // Once Windows has marked it.
            item.DispatcherQueue.TryEnqueue(() => item.IsChecked = on);
            pick();
        };
        return item;
    }

    /// <summary>One line that opens and folds something: an arrow, then <paramref name="line"/>.</summary>
    public static Button FoldLine(FrameworkElement line, string label, bool open, Action click)
    {
        var row = Row(6, 1, Symbol(open ? Icon.ChevronDown : Icon.ChevronRight, 9, Theme.Faint), line);
        row.Padding = new(0, 2, 6, 2);
        var button = Bare(row, label, click);
        button.HorizontalAlignment = HorizontalAlignment.Left;
        AutomationProperties.SetItemStatus(button, open ? L.Text("已展开") : L.Text("已收起"));
        return button;
    }

    /// <summary>A <see cref="FoldLine"/> over what it folds (<paramref name="inside"/>, made when it opens).</summary>
    public static StackPanel Fold(Func<FrameworkElement> line, string label, bool open, Action<bool> turned, Func<UIElement> inside)
    {
        var column = Column(4);
        void Lay(bool focus)
        {
            column.Children.Clear();
            var button = FoldLine(line(), label, open, () =>
            {
                open = !open;
                turned(open);
                Lay(focus: true);
            });
            column.Children.Add(button);
            if (open) column.Children.Add(new Border { Child = inside(), Padding = new(15, 0, 0, 4) });
            if (focus) button.Focus(FocusState.Programmatic);
        }
        Lay(focus: false);
        return column;
    }

    /// <summary>A click in the text itself: 「显示全文」.</summary>
    public static Button Link(string label, Action click)
    {
        var button = Bare(Text(label, Face.Note, Theme.Dim), label, click);
        (button.Padding, button.HorizontalAlignment) = (new(4, 1, 4, 2), HorizontalAlignment.Left);
        return button;
    }

    /// <summary>Words that say how long something has gone on: read again every second while they are on screen.</summary>
    public static TextBlock Ticking(Func<string> words, Face face, Brush color)
    {
        var text = Text(words(), face, color);
        var clock = Microsoft.UI.Dispatching.DispatcherQueue.GetForCurrentThread().CreateTimer();
        clock.Interval = TimeSpan.FromSeconds(1);
        clock.Tick += (_, _) => text.Text = words();
        text.Loaded += (_, _) => clock.Start();
        // Moved in the tree it can be told it left after it is back.
        text.Unloaded += (_, _) => { if (!text.IsLoaded) clock.Stop(); };
        return text;
    }
}
