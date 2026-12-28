using Janus.Base;
using Janus.Wire;

namespace Janus.State;

/// <summary>What is offered over a composer for its draft, and the one the keys are on. The arrows go through it, Tab and Enter take one, Esc closes it until the draft
/// changes.</summary>
public sealed class SuggestionList : Observable
{
    /// <summary>The draft it was closed on.</summary>
    private string? closedAt;
    private string draft = "";

    /// <summary>For the draft as it is now; an answer for an earlier one is not shown.</summary>
    public Suggestions? Now { get; private set; }

    /// <summary>What is open to pick from; none when it is closed.</summary>
    public IReadOnlyList<Suggestions.Row> Rows => Now is { } now && closedAt != draft ? now.Rows : [];
    public int Index { get; private set; }

    /// <summary>The person wrote <paramref name="now"/>.</summary>
    internal void For(string now)
    {
        if (now == draft) return;
        (draft, Now, closedAt) = (now, null, null);
        Tell();
    }

    internal void Take(Suggestions offered)
    {
        if (offered.Draft != draft || offered == Now) return;
        if (offered.Rows != Now?.Rows) Index = 0;
        Now = offered;
        Tell();
    }

    public void Move(int by)
    {
        if (Rows.Count == 0) return;
        Index = (Index + by + Rows.Count) % Rows.Count;
        Tell();
    }

    public void Close()
    {
        closedAt = draft;
        Tell();
    }
}
