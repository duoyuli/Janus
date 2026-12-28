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
    ChevronDown = 0xE70D, ChevronRight = 0xE76C, ChevronUp = 0xE70E, Warning = 0xE7BA, Copy = 0xE8C8, Check = 0xE73E, Steward = 0xE7EE, Person = 0xE77B,
}

/// <summary>The small things pages are made of, each with the look and the name for assistive technology that it has everywhere.</summary>
public static class Parts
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

    public static FontIcon Symbol(Icon icon, double size = 14, Brush? color = null) =>
        new() { Glyph = ((char)icon).ToString(), FontSize = size, FontFamily = Face.Symbols, Foreground = color ?? Theme.Dim };

    public static StackPanel Column(double spacing, params ReadOnlySpan<UIElement?> parts) => Stack(Orientation.Vertical, spacing, parts);
    public static StackPanel Line(double spacing, params ReadOnlySpan<UIElement?> parts) => Stack(Orientation.Horizontal, spacing, parts);

    private static StackPanel Stack(Orientation way, double spacing, ReadOnlySpan<UIElement?> parts)
    {
        var stack = new StackPanel { Orientation = way, Spacing = spacing };
        foreach (var part in parts)
            if (part is not null) stack.Children.Add(part);
        return stack;
    }

    /// <summary>A row whose part <paramref name="wide"/> takes the room the others leave.</summary>
    public static Grid Row(double spacing, int wide, params ReadOnlySpan<UIElement?> parts)
    {
        var row = new Grid { ColumnSpacing = spacing };
        for (var i = 0; i < parts.Length; i++)
        {
            row.ColumnDefinitions.Add(new() { Width = i == wide ? new(1, GridUnitType.Star) : GridLength.Auto });
            if (parts[i] is not { } part) continue;
            Grid.SetColumn((FrameworkElement)part, i);
            row.Children.Add(part);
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

    private static Button Labelled(string label, Action click)
    {
        var button = new Button { Content = label, FontSize = Face.Text.Size, FontFamily = Face.Sans, CornerRadius = Radius.Control, Padding = new(12, 5, 12, 6) };
        Named(button, label);
        button.Click += (_, _) => click();
        return button;
    }

    /// <summary>What the control's own template takes its colors from, given to this one.</summary>
    private static void Paint(Button button, Brush ground, Brush over, Brush pressed, Brush text, Brush line)
    {
        var r = button.Resources;
        (r["ButtonBackground"], r["ButtonBackgroundPointerOver"], r["ButtonBackgroundPressed"]) = (ground, over, pressed);
        (r["ButtonForeground"], r["ButtonForegroundPointerOver"], r["ButtonForegroundPressed"]) = (text, text, text);
        (r["ButtonBorderBrush"], r["ButtonBorderBrushPointerOver"], r["ButtonBorderBrushPressed"], r["ButtonBorderBrushDisabled"]) = (line, line, line, Theme.Clear);
        (button.Background, button.Foreground, button.BorderBrush) = (ground, text, line);
    }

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
}
