using Janus.Design;
using Janus.Markdown;
using Janus.Wire;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Documents;

namespace Janus.Review;

/// <summary>A command, and an edit's lines, as an agent asks about them.</summary>
public static class Code
{
    /// <summary>One taller than <paramref name="tallest"/> scrolls in its place.</summary>
    public static Border Block(string text, double tallest)
    {
        var words = Words(text);
        words.Margin = new(10);
        return new() { Background = Theme.Pane, CornerRadius = Radius.Control, MaxHeight = tallest, Child = Within(words, tallest) };
    }

    private static UIElement Within(UIElement what, double tallest) => double.IsPositiveInfinity(tallest) ? what : new ScrollViewer { Content = what, VerticalScrollBarVisibility = ScrollBarVisibility.Auto };

    /// <summary>One taller than <paramref name="tallest"/> scrolls in its place.</summary>
    public static Border Diff(CallDiff diff, string folder, double tallest = double.PositiveInfinity)
    {
        var path = Words(diff.In(folder));
        (path.Foreground, path.Margin) = (Theme.Dim, new(10, 5, 10, 5));
        return new() { CornerRadius = Radius.Control, MaxHeight = tallest, Child = Within(Lines(diff, path), tallest) };
    }

    /// <summary>An edit's lines, the code in its colors, under <paramref name="path"/> when it is not said above them.</summary>
    public static Border Lines(CallDiff diff, UIElement? path = null)
    {
        var lines = Parts.Column(0, path);
        // Lines of a kind in a row are one block: an edit of a thousand lines is a few, not a thousand.
        var (code, line) = (CodeText.Diff([.. diff.Lines.Select(l => (l.Mark.FirstOrDefault(' '), l.Text))], diff.Path), 0);
        foreach (var (mark, text, starts) in diff.Blocks())
        {
            var block = Words(text);
            block.Margin = new(10, 1, 10, 1);
            if (diff.Gutter is > 0 and var gutter) Quiet(block, text, gutter);
            CodeColors.Paint(block, [.. starts.SelectMany(at => code[line++].Select(run => run with { Start = run.Start + at }))]);
            lines.Children.Add(new Border { Child = block, Background = mark switch { "+" => Theme.AddGround, "-" => Theme.DelGround, _ => Theme.Clear } });
        }
        return new() { Child = lines, Background = Theme.Ground, CornerRadius = Radius.Control, Padding = new(0, 4, 0, 4) };
    }

    /// <summary>The numbers at the start of the lines step back.</summary>
    private static void Quiet(TextBlock block, string text, int gutter)
    {
        var numbers = new TextHighlighter { Foreground = Theme.Faint, Background = Theme.Clear };
        for (var at = 0; at >= 0 && at < text.Length; at = text.IndexOf('\n', at) is >= 0 and var end ? end + 1 : -1) numbers.Ranges.Add(new(at, gutter));
        block.TextHighlighters.Add(numbers);
    }

    private static TextBlock Words(string text)
    {
        var words = Parts.Text(text, Face.MonoText, wrap: true);
        words.IsTextSelectionEnabled = true;
        return words;
    }
}
