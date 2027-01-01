using Janus.Base;
using Janus.Design;
using Janus.Wire;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;

namespace Janus.Review;

/// <summary>
/// A plan an agent wrote and waits to carry out: each way it offers to go on, leaving it, or what to change in it. The conversation shows the plan where it was
/// handed over; where it cannot be shown there, the card has it whole.
/// </summary>
public sealed partial class RequestCard
{
    private void Plan(StackPanel about, StackPanel controls, Action? showAsked)
    {
        if (showAsked is null && card.Text.Length > 0)
        {
            var plan = new MarkdownView(asks.Record.Root.Services.Effects);
            plan.Show(card.Text);
            about.Children.Add(plan);
        }
        var answers = new Flow { Down = 8 };
        foreach (var action in card.Actions)
        {
            void Choose() => _ = asks.Choose(card, action);
            var button = action.Prominent ? Parts.Primary(action.Label, Choose) : Parts.Plain(action.Label, Choose);
            answers.Children.Add(Parts.Helped(Live(button, () => !action.Disabled), action.Help));
        }
        if (showAsked is not null) answers.Children.Add(Parts.Helped(Parts.Link(L.Text("在对话里看"), showAsked), L.Text("滚到对话里的计划")));
        controls.Children.Add(answers);
        if (card.Reply is not null)
        {
            var label = L.Text("要改什么");
            void Change()
            {
                if (asks.Written(card)) _ = asks.Answer(card);
            }
            var note = Live(new TextField(label, asks.Note(card), text => asks.Note(card, text), label, lines: 34, enter: Change));
            settle.Add(() => note.Show(asks.Note(card)));
            var change = Live(Parts.Plain(L.Text("让它改"), Change), () => asks.Written(card));
            change.VerticalAlignment = VerticalAlignment.Bottom;
            controls.Children.Add(Parts.Row(8, 0, note, change));
        }
        Add(controls, card.Footnote, Face.Note, Theme.Faint);
    }
}
