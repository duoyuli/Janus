using Janus.Base;
using Janus.Design;
using Janus.People;
using Janus.State;
using Janus.Wire;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Controls;

namespace Janus.Runs;

/// <summary>The small things a task's panel is made of.</summary>
internal static class Bits
{
    /// <summary>How something stands, in the color of what waits on the person when it does.</summary>
    public static TextBlock Standing(string words, Tone tone) => Parts.Text(words, Face.Note, tone is Tone.Amber or Tone.Red ? Theme.You : Theme.Faint);

    public static TextBlock Id(string id) => Parts.Text(id, Face.MonoText, Theme.Faint);

    public static TextBlock Quiet(string words) => Parts.Text(words, Face.Note, Theme.Faint, wrap: true);

    public static Border Tag(string words) =>
        new() { Child = Parts.Text(words, Face.Fine, Theme.Dim), Background = Theme.Up2, CornerRadius = Radius.Chip, Padding = new(6, 1, 6, 2), VerticalAlignment = VerticalAlignment.Center };

    /// <summary>The heading of a part of what a panel shows.</summary>
    public static TextBlock Title(string words)
    {
        var title = Parts.Heading(Parts.Text(words, Face.NoteStrong, Theme.Dim));
        title.Margin = new(0, 8, 0, 0);
        return title;
    }

    /// <summary>Words to read and to copy from.</summary>
    public static TextBlock Read(string words, Face? face = null, Microsoft.UI.Xaml.Media.Brush? color = null)
    {
        var text = Parts.Text(words, face ?? Face.Note, color ?? Theme.Dim, wrap: true);
        text.IsTextSelectionEnabled = true;
        return text;
    }

    /// <summary>What the work is held to, as the lead wrote it.</summary>
    public static StackPanel Criteria(IEnumerable<string> all) => Parts.Column(6, [.. all.Select(c => Parts.Row(8, 1, Dot(), Read(c, Face.Text, Theme.Ink)))]);

    private static TextBlock Dot()
    {
        var dot = Parts.Text("·", Face.Text, Theme.Faint);
        dot.VerticalAlignment = VerticalAlignment.Top;
        AutomationProperties.SetAccessibilityView(dot, Microsoft.UI.Xaml.Automation.Peers.AccessibilityView.Raw);
        return dot;
    }

    /// <summary>A piece of work in a line, which opens it: which it is, who is on it and how it stands.</summary>
    public static Button Subtask(RecordModel run, TeamView team, SidePanel panel, string id)
    {
        var task = team.Subtask(id);
        var who = run.Who(task?.Member ?? "");
        var number = Id(id);
        number.MinWidth = 34;
        var row = Parts.Row(8, 2, number, new Avatar(run.Root, who, 20), Parts.Text(task?.Title ?? id), Parts.Text(who.Name, Face.Note, Theme.Faint), task is null ? null : Standing(task.Pill.Text, task.Pill.Tone));
        return Line(row, $"{id} {task?.Title} · {who.Name} · {task?.Pill.Text}", () => panel.Show(new PanelTab.Subtask(id)));
    }

    /// <summary>What <paramref name="id"/>'s line is drawn from.</summary>
    public static object? Drawn(RecordModel run, TeamView team, string id) => team.Subtask(id) is { } t ? (t.Title, t.Pill, run.Who(t.Member)) : null;

    public static Button Line(Grid row, string label, Action click)
    {
        (row.Padding, row.BorderBrush, row.BorderThickness) = (new(4, 7, 4, 7), Theme.Line, new(0, 1, 0, 0));
        var button = Parts.Bare(row, label, click);
        (button.HorizontalAlignment, button.BorderThickness, button.CornerRadius) = (HorizontalAlignment.Stretch, new(0), new(0));
        return button;
    }

    /// <summary>Who a panel is about: their face, their name with <paramref name="tags"/>, how they run, and how it stands at the end.</summary>
    public static Grid Who(RecordModel run, string member, MemberLine? line, TextBlock? standing, params ReadOnlySpan<UIElement?> tags)
    {
        var who = run.Who(member);
        var name = Parts.Line(8, [Parts.Text(who.Name, Face.Strong), .. tags]);
        var setup = string.Join(" · ", new[] { line?.Setup, line?.Version }.Where(s => !string.IsNullOrEmpty(s)));
        return Parts.Row(10, 1, new Avatar(run.Root, who, 30), Parts.Column(0, name, setup.Length == 0 ? null : Tip(Parts.Text(setup, Face.Note, Theme.Faint), setup)), standing);
    }

    public static T Tip<T>(T on, string words) where T : DependencyObject
    {
        ToolTipService.SetToolTip(on, words);
        return on;
    }
}
