using Janus.Base;
using Janus.Design;
using Janus.Platform;
using Janus.Review;
using Janus.State;
using Janus.Wire;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;

namespace Janus.Session;

/// <summary>What a call did, under its line: the lines it changed, and the end of what its command wrote.</summary>
internal static class ToolOutput
{
    /// <summary>The changes a call made: the beginning of them, all of them a click away (<paramref name="key"/> in <paramref name="opened"/>).</summary>
    public static StackPanel Changes(Many<CallDiff> diffs, string folder, string key, HashSet<string> opened)
    {
        var column = Parts.Column(6);
        var (cuts, total, rest) = (CallDiff.Cuts(diffs), diffs.Sum(d => d.Lines.Count), diffs.Sum(d => d.Rest));
        // One file is named by the call's own line.
        var named = diffs.Select(d => d.Path).Distinct().Count() > 1;
        void Lay()
        {
            column.Children.Clear();
            var all = opened.Contains(key);
            foreach (var diff in CallDiff.Aligned(all ? diffs : CallDiff.Beginning(diffs))) column.Children.Add(named ? Code.Diff(diff, folder) : Code.Lines(diff));
            if (cuts)
                column.Children.Add(Parts.Link(all ? L.Text("收起") : L.Text($"显示全部 {total} 行"), () =>
                {
                    _ = all ? opened.Remove(key) : opened.Add(key);
                    Lay();
                }));
            if ((all || !cuts) && LeftOut(rest) is { } more) column.Children.Add(more);
        }
        Lay();
        return column;
    }

    /// <summary>That <paramref name="rest"/> lines of a change come after those shown; null for none.</summary>
    public static TextBlock? LeftOut(int rest) => rest == 0 ? null : Parts.Text(L.Text($"还有 {rest} 行没有显示，完整内容在工作目录里查看。"), Face.Note, Theme.Faint, wrap: true);

    /// <summary>A command and the end of what it wrote, as a terminal ends. All of it opens from its foot.</summary>
    public static Border Tail(OutputTail tail, Action open)
    {
        var asked = Parts.Text($"$ {tail.Command}", Face.MonoText, Theme.Ink, wrap: true);
        (asked.MaxLines, asked.TextTrimming, asked.IsTextSelectionEnabled) = (3, TextTrimming.CharacterEllipsis, true);
        var wrote = Parts.Text(tail.Text, Face.MonoText, Theme.Dim, wrap: true);
        wrote.IsTextSelectionEnabled = true;
        var words = Parts.Column(2, asked, wrote);
        words.Margin = new(10);
        var foot = tail.Cut.Length == 0 ? null : new Border
        {
            Child = Parts.Row(8, 0, Parts.Text(tail.Cut, Face.Note, Theme.Faint), Parts.Link(L.Text("全部输出"), open)),
            Padding = new(10, 3, 6, 3), BorderBrush = Theme.Line, BorderThickness = new(0, 1, 0, 0),
        };
        return new() { Child = Parts.Column(0, words, foot), Background = Theme.Up, BorderBrush = Theme.Edge, BorderThickness = new(1), CornerRadius = Radius.Field };
    }

    /// <summary>What a call was given, and under it what it gave back.</summary>
    public static StackPanel Whole(string given, string output, Line.Tool tool, ISystemEffects effects) => Parts.Column(8,
    [
        given.Length == 0 ? null : Part(tool.Tail is not null || tool.Since is not null ? L.Text("命令") : L.Text("输入"), given, effects),
        output.Length == 0 ? null : Part(L.Text("输出"), output, effects),
        .. tool.Cut.Select(c => Parts.Text(c, Face.Fine, Theme.Faint, wrap: true)),
    ]);

    private static StackPanel Part(string title, string text, ISystemEffects effects) => Parts.Column(4, Parts.Text(title, Face.Note, Theme.Faint), new CodeBox(effects, text));
}

/// <summary>A part of a running call that follows what its session writes: drawn again only when <paramref name="of"/> says something else, so that the line over it, and the rows
/// round it, stay as they are.</summary>
internal sealed partial class RunningPart : View
{
    public RunningPart(Conversation talk, Func<object?> of, Func<UIElement?> draw)
    {
        var drawn = of();
        Content = draw();
        Watch(talk, () =>
        {
            if (of() is var now && Equals(now, drawn)) return;
            drawn = now;
            Content = draw();
        }, nameof(Conversation.Preview));
    }
}
