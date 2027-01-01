using Janus.Base;
using Janus.Design;
using Janus.State;
using Janus.Wire;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Controls;

namespace Janus.Session;

/// <summary>A message on its way: when it goes in, the first of what it says, and what the person can still do to it, as the server says.</summary>
internal static class WaitingRow
{
    /// <summary>Narrower than this, the words are over the rest and not between it.</summary>
    private const double Together = 480;

    public static Grid Of(RecordModel run, Conversation talk, Pending message)
    {
        var when = Parts.Line(8, message.Moving ? Parts.Turning(12) : null, Parts.Text(message.Label, Face.Note, message.Tone is Tone.Red or Tone.Amber ? Theme.You : Theme.Faint));
        var words = Parts.Row(6, 1, message.Images.Count == 0 ? null : SaidBubble.Pictures(run, message.Images, 20), message.Text.Length == 0 ? null : Two(message.Text));
        var free = !talk.Changing(message);
        var acts = Parts.Line(2, [.. message.Acts.Select(a =>
        {
            var button = Parts.Link(a.Label, () => _ = run.Do(talk, message, a.Act));
            button.IsEnabled = free;
            // Its name says which message: several of them have the same buttons.
            AutomationProperties.SetName(button, message.Text.Length == 0 ? a.Label : $"{a.Label} {message.Text}");
            return Parts.Helped(KeyedPanel.Renamed(button, $"{a.Act}"), a.Help);
        })]);
        when.VerticalAlignment = words.VerticalAlignment = acts.VerticalAlignment = VerticalAlignment.Center;
        var row = new Grid { ColumnSpacing = 8, RowSpacing = 2, Children = { when, words, acts } };
        row.ColumnDefinitions.Add(new() { Width = GridLength.Auto });
        row.ColumnDefinitions.Add(new() { Width = new(1, GridUnitType.Star) });
        row.ColumnDefinitions.Add(new() { Width = GridLength.Auto });
        row.RowDefinitions.Add(new() { Height = GridLength.Auto });
        row.RowDefinitions.Add(new() { Height = GridLength.Auto });
        void Lay(bool together)
        {
            Grid.SetColumn(words, together ? 1 : 0);
            Grid.SetColumnSpan(words, together ? 1 : 3);
            Grid.SetRow(when, together ? 0 : 1);
            Grid.SetRow(acts, together ? 0 : 1);
            Grid.SetColumn(acts, 2);
        }
        Lay(true);
        row.SizeChanged += (_, e) => { if (e.NewSize.Width >= Together != e.PreviousSize.Width >= Together || e.PreviousSize.Width == 0) Lay(e.NewSize.Width >= Together); };
        return row;
    }

    /// <summary>The first two lines of a message: a long one does not take the room of the conversation. The pointer on it shows the rest.</summary>
    private static TextBlock Two(string text)
    {
        var words = Parts.Text(text, Face.Note, Theme.Dim, wrap: true);
        (words.MaxLines, words.TextTrimming) = (2, TextTrimming.CharacterEllipsis);
        ToolTipService.SetToolTip(words, text);
        return words;
    }
}
