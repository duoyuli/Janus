using System.Globalization;
using Janus.Base;
using Janus.Wire;

namespace Janus.State;

/// <summary>What the person does with the requests of one record: what they wrote and picked and did not send yet, by the card's key, and which answers are on
/// their way. A card is drawn from it and can go and come back, or be there twice, with nothing lost.</summary>
/// <param name="kept">Told of a request that waits no more, and not for an answer from here, with what the person had written on it.</param>
public sealed class Asks(IRecord record, Action<AskCard, string>? kept = null) : Observable
{
    private readonly Dictionary<string, string> notes = [];
    private readonly Dictionary<string, Dictionary<string, Json>> forms = [];
    /// <summary>The answers on their way, each with the record's position when it went.</summary>
    private readonly Dictionary<string, int> sent = [];
    private int position;
    /// <summary>Those the page shows.</summary>
    private IReadOnlyCollection<AskCard> shown = [];

    public IRecord Record { get; } = record;

    /// <summary>What changes as the person types and picks.</summary>
    public const string Drafts = nameof(Drafts);
    /// <summary>What changes as an answer goes.</summary>
    public const string Sending = nameof(Sending);

    /// <summary>The page shows <paramref name="cards"/>, those of the record at event <paramref name="seq"/>.</summary>
    public void Show(IReadOnlyCollection<AskCard> cards, int seq)
    {
        position = seq;
        var gone = shown.Where(was => cards.All(c => c.Key != was.Key)).ToList();
        shown = cards;
        foreach (var card in gone)
        {
            // What came of an answer still on its way decides.
            if (going.Contains(card.Key)) continue;
            // With an answer that arrived, the words went.
            if (sent.ContainsKey(card.Key)) Drop(card);
            else Keep(card);
        }
        // An answer that arrived took its card away. One still there after it can be given again.
        var over = sent.Where(s => seq > s.Value && !going.Contains(s.Key) || cards.All(c => c.Key != s.Key)).Select(s => s.Key).ToList();
        foreach (var key in over) sent.Remove(key);
        if (over.Count > 0) Tell(Sending);
    }

    private void Keep(AskCard card)
    {
        var words = card.Written(Note(card), forms.GetValueOrDefault(card.Key) ?? []);
        Drop(card);
        if (words.Length > 0) kept?.Invoke(card, words);
    }

    private void Drop(AskCard card)
    {
        notes.Remove(card.Key);
        forms.Remove(card.Key);
    }

    /// <summary>Those whose request has no reply yet.</summary>
    private readonly HashSet<string> going = [];

    /// <summary>The answer to it went, and the page does not show yet what came of it.</summary>
    public bool Sent(AskCard card) => sent.ContainsKey(card.Key);

    public bool Open(AskCard card) => card.Answerable && !Sent(card);

    // MARK: What is written

    internal void TakeDrafts(Asks was)
    {
        foreach (var (key, note) in was.notes) notes[key] = note;
        foreach (var (key, form) in was.forms) forms[key] = form;
        // One that goes before this page reads the record leaves its words here too. One answered took them along.
        shown = [.. was.shown.Where(c => !was.Sent(c))];
        Tell(Drafts);
    }

    public string Note(AskCard card) => notes.GetValueOrDefault(card.Key, "");

    public bool Written(AskCard card) => !string.IsNullOrWhiteSpace(Note(card));

    public void Note(AskCard card, string text)
    {
        if (Note(card) == text) return;
        notes[card.Key] = text;
        Tell(Drafts);
    }

    public Json Value(AskCard card, string field) => forms.GetValueOrDefault(card.Key)?.GetValueOrDefault(field) ?? Json.Null;

    public void Value(AskCard card, string field, Json value)
    {
        if (Value(card, field) == value) return;
        if (!forms.TryGetValue(card.Key, out var form)) forms[card.Key] = form = [];
        form[field] = value;
        Tell(Drafts);
    }

    /// <summary>What is typed in a number's field; what is no number counts as nothing.</summary>
    public void Number(AskCard card, string field, string typed) => Value(card, field,
        double.TryParse(typed.Trim(), NumberStyles.Float, CultureInfo.InvariantCulture, out var n) && double.IsFinite(n) ? n : Json.Null);

    public bool Picked(AskCard card, AskField field, AskField.Choice choice) =>
        Value(card, field.Key) is var now && (field.Kind == AskField.Kinds.Multi ? now.Array.Contains(choice.Value) : now == choice.Value);

    /// <summary>Pick <paramref name="choice"/>, or take it back when it is the one picked.</summary>
    public void Pick(AskCard card, AskField field, AskField.Choice choice)
    {
        var picked = Picked(card, field, choice);
        if (field.Kind != AskField.Kinds.Multi) Value(card, field.Key, picked ? Json.Null : choice.Value);
        else
        {
            var now = Value(card, field.Key).Array;
            Value(card, field.Key, Json.List(picked ? now.Where(v => v != choice.Value) : now.Append(choice.Value)));
        }
    }

    /// <summary>What a form still needs before it can go, by the names the card shows.</summary>
    public IReadOnlyList<string> Missing(AskCard card) => Filled(card, "")?.Missing ?? [];

    private (Json Body, IReadOnlyList<string> Missing)? Filled(AskCard card, string option) =>
        card.Reply?.Fill(option, Note(card), forms.GetValueOrDefault(card.Key) ?? []);

    // MARK: Answering

    /// <summary>Answer with option <paramref name="option"/> and what is written as a note to it; without one, with what is written or filled in. Nothing goes
    /// while something it needs is missing.</summary>
    public Task Answer(AskCard card, string option = "") => Filled(card, option) is { Missing.Count: 0 } filled ? Send(card, filled.Body) : Task.CompletedTask;

    /// <summary>Send a form back unfilled: `decline` lets the agent go on without it, `cancel` takes the request away.</summary>
    public Task Refuse(AskCard card, string action) => card.Reply is { } reply ? Send(card, reply.Body.With("action", action)) : Task.CompletedTask;

    /// <summary>One of an approval's own answers.</summary>
    public Task Choose(AskCard card, QuickAction action) => action.Disabled ? Task.CompletedTask : Send(card, action.Body);

    /// <summary>The approval over the composer, answered from the keyboard: the answer the server suggests, or the plain refusal. Whether it has that one.</summary>
    public bool AnswerDocked(AskCard card, bool deny)
    {
        if (Docked(card, deny) is not { } action) return false;
        _ = Choose(card, action);
        return true;
    }

    internal QuickAction? Docked(AskCard card, bool deny) =>
        card.Kind != AskCard.Kinds.Approval || !Open(card) ? null : card.Actions.FirstOrDefault(a => !a.Disabled && (deny ? a.Deny : a.Prominent));

    /// <summary>Once: a second click while the first is on its way does nothing. One that did not arrive can be given again, with what was written still there.</summary>
    private async Task Send(AskCard card, Json body)
    {
        if (!Open(card)) return;
        sent[card.Key] = position;
        going.Add(card.Key);
        Tell(Sending);
        var arrived = false;
        try { arrived = await (card.Of is { } work ? Record.ActOn(work, body) : Record.Act(body)); }
        finally
        {
            going.Remove(card.Key);
            if (!arrived && sent.Remove(card.Key)) Tell(Sending);
            // Its card went while the answer was on its way.
            if (shown.All(c => c.Key != card.Key))
            {
                if (arrived) Drop(card);
                else Keep(card);
            }
        }
    }
}
