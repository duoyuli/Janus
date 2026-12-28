using Janus.Base;

namespace Janus.Wire;

/// <summary>An Agent out of quota, which those on it wait for: what stopped, and how they can go on (`QuotaAsk` in `backend/crates/janus-model/src/pending.rs`).</summary>
/// <param name="Key">What answers it.</param>
/// <param name="Members">Those who stopped, by member id.</param>
/// <param name="Line">What it did to the record: who stopped, who goes on.</param>
/// <param name="Resets">Until when the Agent said it has no quota; empty when it did not.</param>
/// <param name="Note">When to say it is dealt with.</param>
/// <param name="Stay">What the button that goes on on this Agent says.</param>
/// <param name="Choices">The Agents they can go on on, the likeliest first.</param>
/// <param name="Suggested">The one of them the server suggests; empty when there is none.</param>
public sealed record QuotaWait(string Key, string Agent, Many<string> Members, string Title, string Line, string Resets, string Note, string Stay, Many<QuotaWait.Choice> Choices, string Suggested)
{
    /// <param name="Line">What changes for them on it.</param>
    /// <param name="GoOn">What the button that goes on on it says.</param>
    public sealed record Choice(string Agent, string Name, string Line, string GoOn);

    /// <summary>Those among what waits on the person in a record's view.</summary>
    public static Many<QuotaWait> All(Json pending) => [.. pending.Array.Where(p => !p["quota"].IsNull).Select(p =>
    {
        var q = p["quota"];
        return new QuotaWait(p["decision"].Str, q["agent"]["name"].Str, [.. p["members"].Strings], p["title"].Str, q["line"].Str, q["resets"].Str, q["note"].Str, q["goOn"].Str,
            [.. q["choices"].Array.Select(c => new Choice(c["agent"].Str, c["name"].Str, c["line"].Str, c["goOn"].Str))], q["suggested"].Str);
    })];
}
