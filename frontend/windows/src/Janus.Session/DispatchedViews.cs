using Janus.Base;
using Janus.Design;
using Janus.People;
using Janus.State;
using Janus.Wire;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Media;

namespace Janus.Session;

/// <summary>Over a chat that hands work out: how much of it goes on and what waits on the person, in a line that opens to each. Nothing once all of it is done.</summary>
internal sealed partial class DispatchedStrip : View
{
    private readonly RecordModel run;
    private readonly KeyedPanel lines = new();
    private bool open;

    public DispatchedStrip(RecordModel run)
    {
        this.run = run;
        Content = lines;
        Watch(run, Draw, nameof(RecordModel.View));
    }

    private void Draw()
    {
        var work = run.View.Dispatched;
        lines.Show(work.Lines.Length == 0 ? [] : [new("line", (work, open), () => Strip(work))]);
    }

    private Border Strip(DispatchedWork work)
    {
        var line = Parts.FoldLine(Parts.Line(0, Said(work.Line, Face.Note, Theme.Dim), work is { Line.Length: > 0, WaitingLine.Length: > 0 } ? Said(L.Text("，"), Face.Note, Theme.Dim) : null, Said(work.WaitingLine, Face.NoteStrong, Theme.You)), work.Lines, open, () =>
        {
            open = !open;
            Draw();
        });
        // Many of them scroll in their place and leave the conversation its room.
        var all = !open ? null : new ScrollViewer { Content = Parts.Column(0, [.. work.Items.Select(Line)]), MaxHeight = 200, Margin = new(0, 4, 0, 0) };
        return new() { Child = Parts.Column(0, line, all), Padding = new(24, 6, 16, 6), BorderBrush = Theme.Line, BorderThickness = new(0, 0, 0, 1) };
    }

    private static TextBlock? Said(string line, Face face, Brush ink) => line.Length == 0 ? null : Parts.Text(line, face, ink);

    private Button Line(Dispatched item)
    {
        // Who does it stands by what it is, and a long title gives way.
        var what = Parts.Row(12, 0, Parts.Text(item.Title), Parts.Text(item.Who, Face.Note, Theme.Faint));
        what.HorizontalAlignment = HorizontalAlignment.Left;
        return SubtaskLine.Across(Parts.Row(8, 1, new Avatars(run.Root, item.People, 20, 3), what, DispatchedCard.State(item)),
            $"{item.Title} · {item.Who} · {item.State.Text}", () => run.Open(item));
    }
}

/// <summary>Work the agent handed out, where it did so in the conversation: what it is, who does it and how it stands now.</summary>
internal static class DispatchedCard
{
    public static Border Of(RecordModel run, Dispatched item)
    {
        var about = Parts.Text(string.Join(" · ", new[] { item.Who, item.Detail }.Where(s => s.Length > 0)), Face.Note, Theme.Dim);
        var ways = Parts.Line(4, Act(L.Text("打开"), () => run.Open(item)), item.CanStop ? Act(L.Text("停止"), () => _ = run.Stop(item)) : null);
        // The words of the last end under how it stands.
        ways.Margin = new(0, 0, -4, 0);
        var face = new Avatars(run.Root, item.People, 28, 3) { VerticalAlignment = VerticalAlignment.Top };
        // Several cards have the same buttons: each says whose it is.
        Button Act(string words, Action act) => Parts.Named(Parts.Link(words, act), $"{words} {item.Title}");
        return Parts.Named(new Border
        {
            Child = Parts.Row(10, 1, face, Parts.Column(2, Parts.Row(10, 0, Parts.Text(item.Title, Face.Strong), State(item)), Parts.Row(10, 0, about, ways))),
            Background = Theme.Up, BorderBrush = Theme.Edge, BorderThickness = new(1), CornerRadius = Radius.Pane, Padding = new(14, 11, 14, 9),
        }, item.Title);
    }

    /// <summary>How it stands: what waits on the person stands out.</summary>
    public static TextBlock State(Dispatched item)
    {
        Brush ink = item.Waiting || item.State.Tone == Tone.Red ? Theme.You : Theme.Faint;
        return Parts.Text(item.State.Text, item.Waiting ? Face.NoteStrong : Face.Note, ink);
    }
}
