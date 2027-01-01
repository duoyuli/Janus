using Janus.Base;
using Janus.Wire;

namespace Janus.State;

/// <summary>What is offered beside a composer for its draft, and the one the keys are on. The arrows go through it, Tab and Enter take one, Esc closes it until the draft
/// changes.</summary>
/// <param name="pick">Puts the one taken into the draft.</param>
public sealed class SuggestionList(Action<Suggestions.Row> pick) : Observable
{
    /// <summary>The draft it was closed on.</summary>
    private string? closedAt;
    private string draft = "";
    private Caret? caret;
    private Suggestions? offered;
    /// <summary>The person took the first one there will be, while <see cref="Waiting"/>: what the key does where there turns out to be none.</summary>
    private Action? taking;

    /// <summary>What the server said of the draft as it is now.</summary>
    public Suggestions? Now => offered?.Draft == draft ? offered : null;

    /// <summary>What is open to pick from; none when it is closed. What was offered a letter ago stays in view until the server has said what there is now.</summary>
    public IReadOnlyList<Suggestions.Row> Rows => closedAt != draft && offered is { } said && (said.Fits(Cut) || said.Leads(Cut)) ? said.Rows : [];
    public string? Note => offered?.Note;
    public int Index { get; private set; }

    private bool Waiting => Rows.Count > 0 && offered?.Fits(Cut) == false;

    /// <summary>The draft before the caret and after it.</summary>
    internal (string Before, string After) Cut => Caret.Cut(draft, caret);

    /// <summary>Where the caret goes in <paramref name="text"/>; null where nothing says.</summary>
    public int? At(string text) => caret?.Text == text ? caret.At : null;

    /// <summary>The caret is at <paramref name="now"/>. Told before the draft it is in.</summary>
    public void Stand(Caret now)
    {
        if (now == caret) return;
        caret = now;
        Moved();
    }

    /// <summary>The draft is <paramref name="now"/>.</summary>
    internal void For(string now)
    {
        if (now == draft) return;
        // Written on: a key that waits was for what stood there.
        (draft, closedAt, taking) = (now, null, null);
        if (now.Length == 0) offered = null;
        Moved();
    }

    private void Moved()
    {
        if (!Waiting) taking = null;
        Tell();
    }

    internal void Take(Suggestions said)
    {
        if (said.Draft != draft || said == offered) return;
        if (!said.Rows.Equals(offered?.Rows)) Index = 0;
        offered = said;
        var (none, first) = (taking, Rows is [var row, ..] ? row : null);
        taking = null;
        Tell();
        if (none is null) return;
        if (first is not null) pick(first);
        else none();
    }

    /// <summary>The server did not say what there is for <paramref name="asked"/>: what was offered before is for another draft.</summary>
    internal void Unsaid(string asked)
    {
        if (asked != draft) return;
        var none = taking;
        Clear();
        none?.Invoke();
    }

    /// <summary>Nothing is offered any more.</summary>
    internal void Clear()
    {
        if (offered is null) return;
        (offered, taking) = (null, null);
        Tell();
    }

    public void Move(int by)
    {
        if (Rows.Count == 0) return;
        Index = (Index + by + Rows.Count) % Rows.Count;
        Tell();
    }

    /// <summary>Take the one the keys are on. What was offered a letter ago is not taken from: the first of what comes is, and where nothing comes the key does what it does without a
    /// list (<paramref name="none"/>).</summary>
    public void Accept(Action? none = null)
    {
        if (Waiting) taking = none ?? (() => { });
        else if (Rows is { Count: > 0 } rows) pick(rows[Index]);
    }

    public void Pick(Suggestions.Row row) => pick(row);

    public void Close()
    {
        (closedAt, taking) = (draft, null);
        Tell();
    }
}
