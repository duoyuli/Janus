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

    /// <summary>Who a panel is about: their face, their name with <paramref name="tags"/>, how they run, and how it stands at the end.</summary>
    public static Grid Who(RecordModel run, string member, MemberLine? line, TextBlock? standing, params ReadOnlySpan<UIElement?> tags)
    {
        var who = run.Who(member);
        var name = Parts.Line(8, [Parts.Text(who.Name, Face.Strong), .. tags]);
        var setup = string.Join(" · ", new[] { line?.Setup, line?.Version }.Where(s => !string.IsNullOrEmpty(s)));
        return Parts.Row(10, 1, SpeakerLine.Card(run.Root, run.Speaker(member), new Avatar(run.Root, who, 30)), Parts.Column(0, name, setup.Length == 0 ? null : Tip(Parts.Text(setup, Face.Note, Theme.Faint), setup)), standing);
    }

    public static T Tip<T>(T on, string words) where T : DependencyObject
    {
        ToolTipService.SetToolTip(on, words);
        return on;
    }
}
