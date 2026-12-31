using Janus.Base;
using Janus.Design;
using Janus.People;
using Janus.State;
using Janus.Wire;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Media;

namespace Janus.Review;

/// <summary>Work the agent handed out, where it did so in the conversation: what it is, whom it went to, where it works and how it stands now.</summary>
public static class DispatchedCard
{
    public static Border Of(IDoors doors, Dispatched item)
    {
        var about = Parts.Text(item.About, Face.Note, Theme.Dim, wrap: true);
        about.VerticalAlignment = VerticalAlignment.Top;
        var ways = Parts.Line(4, Act(L.Text("打开"), () => doors.Go(new Shown.Place.Record(item.Id, item.Owner))), item.CanStop ? Act(L.Text("停止"), () => _ = doors.Stop(item)) : null);
        // The words of the last end under how it stands.
        ways.Margin = new(0, 0, -4, 0);
        var face = new Avatars(doors.Root, item.People, 28, 3) { VerticalAlignment = VerticalAlignment.Top };
        // Several cards have the same buttons: each says whose it is.
        Button Act(string words, Action act) => Parts.Named(Parts.Link(words, act), L.Text($"{words}「{item.Title}」"));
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
