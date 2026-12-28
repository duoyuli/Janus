using Janus.Base;

namespace Janus.State;

/// <summary>A digital employee being changed: the record as saved and as it stands in the form, the picture chosen, and what the server says of the draft. `EmployeesStore` keeps one per employee, so
/// what was written stays while the person looks at someone else; the sheet of a new one has its own.</summary>
public sealed class EmployeeEdit(Json employee) : Observable
{
    public Json Original { get; private set; } = employee;

    public Json Draft { get; private set => Set(ref field, value); } = employee;

    /// <summary>The picture chosen in place of the one it has: a default face or an image file.</summary>
    public byte[]? Picture { get; set => Set(ref field, value); }

    /// <summary>What the server says of the draft (`POST /api/employees/draft`): whether it may lead, its Agent's controls with the draft's values, someone much like it. Null until it said.</summary>
    public Json Judged { get; internal set => Set(ref field, value); } = Json.Null;

    public bool Saving { get; internal set => Set(ref field, value); }

    /// <summary>What <see cref="Judged"/> was last asked of.</summary>
    internal object? Asked { get; set; }

    /// <summary>Empty for a new one.</summary>
    public string Id => Draft["id"].Str;
    public string Name => Draft["name"].Str;
    public bool Dirty => Draft != Original || Picture is not null;
    public bool Unnamed => string.IsNullOrWhiteSpace(Name);

    public void Put(string field, Json value) => Draft = Draft.With(field, value);

    /// <summary>On another Agent, what was chosen of the one before means nothing.</summary>
    public void Bind(string agent)
    {
        if (agent != Draft["agent"].Str) Draft = Draft.With("agent", agent).With("model", "").With("effort", "").With("session", Json.Of([]));
    }

    /// <param name="efforts">The levels each model offers: one <paramref name="model"/> does not offer goes.</param>
    public void Pick(string model, Json efforts)
    {
        var next = Draft.With("model", model);
        Draft = efforts[model]["options"].Array.Any(o => o["value"] == Draft["effort"]) ? next : next.With("effort", "");
    }

    /// <summary>One of the Agent's own choices. Choosing its default leaves it out, so the employee follows the default if that changes.</summary>
    public void Choose(Json control, Json value)
    {
        var session = Draft["session"].Object.Where(s => s.Key != control["id"].Str);
        Put("session", Json.Map(value == control["default"] ? session : session.Append(new(control["id"].Str, value))));
    }

    /// <summary>The record was read again: what was not changed here takes its new value, what was stays.</summary>
    internal void Follow(Json now)
    {
        if (now == Original) return;
        var next = now;
        foreach (var (key, mine) in Draft.Object)
            if (mine != Original[key]) next = next.With(key, mine);
        Original = now;
        if (Draft == next) Tell(nameof(Original));
        else Draft = next;
    }

    /// <summary>Saved, or let go: the form is the record again.</summary>
    public void Settle(Json? now = null)
    {
        Original = now ?? Original;
        (Draft, Picture) = (Original, null);
    }
}
