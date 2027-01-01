using Janus.Base;
using Janus.Review;
using Janus.State;
using Janus.Wire;
using Microsoft.UI.Xaml;

namespace Janus.Session;

/// <summary>A question or an approval where it was asked: answered right there while it waits on the person, but for one that is answered over the box the person writes in or on the card of the delivery.</summary>
internal static class AskedView
{
    private enum Place { Read, Here, Docked }

    /// <summary>What it shows of the record besides itself, so that it is drawn again when that changes.</summary>
    public static object? Drawn(RecordModel run, Conversation? talk, Shown.Asked asked) => At(run, talk, asked) is var (place, card) && card is not null ? (place, card, run.View.Diffs(card)) : null as object;

    /// <param name="talk">The conversation it is in; null where there is none to write in under it.</param>
    /// <param name="who">Who asks.</param>
    public static FrameworkElement Of(RecordModel run, Conversation? talk, Shown.Asked asked, Person who, ShownViews views) => At(run, talk, asked) switch
    {
        (Place.Docked, _) when !asked.Plan => ShownViews.Docked(asked),
        (Place.Here, { } card) => new RequestCard(run.Asks, card, diffs: run.View.Diffs(card)),
        _ => views.Asked(asked, who),
    };

    private static (Place, AskCard?) At(RecordModel run, Conversation? talk, Shown.Asked asked) =>
        asked.Card(run.View.Cards) is not { } card || run.Delivery.Delivery?.Decisions.Any(d => d.Key == card.Key) == true ? (Place.Read, null)
            : talk is not null && run.Docks(talk) && talk.Waiting.Any(w => w.Card.Key == card.Key) ? (Place.Docked, card) : (Place.Here, card);
}
