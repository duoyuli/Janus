using Janus.Base;

namespace Janus.Wire;

/// <summary>One person's place in a team.</summary>
/// <param name="Clones">How many of them work at once; the lead is always one.</param>
/// <param name="Job">What an Agent itself is there for this time; empty leaves it to the lead.</param>
public sealed record Seat(One Who, int Clones = 1, string Job = "")
{
    public static Seat? Of(Json j) => One.Of(j) is { } who ? new(who, j["clones"].Int ?? 1, j["job"].Str) : null;

    public Json Json
    {
        get
        {
            var j = Who.Json;
            if (Clones > 1) j = j.With("clones", Clones);
            return Job.Length > 0 ? j.With("job", Job) : j;
        }
    }
}

/// <summary>Several who work together: the lead, one of <paramref name="Seats"/>, and the rest.</summary>
/// <param name="Lead">Who leads it; null while no one in it can.</param>
/// <param name="Preset">The preset it was made from and changed for this once.</param>
public sealed record Crew(One? Lead, Many<Seat> Seats, string? Preset = null)
{
    public static readonly Crew Empty = new(null, []);

    public static Crew Of(Json j) => new(One.Of(j["lead"]), [.. j["seats"].Array.Select(Seat.Of).OfType<Seat>()], j["preset"].String);

    public Json Json
    {
        get
        {
            var j = Json.Of(("lead", Lead?.Json ?? Json.Null), ("seats", Json.List(Seats.Select(s => s.Json))));
            return Preset is { } preset ? j.With("preset", preset) : j;
        }
    }

    /// <summary>Everyone, the lead first.</summary>
    public IEnumerable<Seat> People => Seats.OrderBy(s => s.Who != Lead);

    /// <summary>Everyone at work, each clone counted.</summary>
    public int Sessions => Seats.Sum(s => s.Who == Lead ? 1 : s.Clones);

    public bool Has(One one) => Seats.Any(s => s.Who == one);

    /// <summary>The same people, as many of each, under the same lead.</summary>
    public bool Same(Crew other) => Lead == other.Lead && Seats.ToHashSet().SetEquals(other.Seats);
}
