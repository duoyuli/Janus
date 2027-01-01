using Janus.Base;
using Janus.Wire;

namespace Janus.State;

/// <summary>A team as the person puts it together: who is in it, who leads, how many of each work at once, what an Agent itself is there for.</summary>
/// <param name="emptiable">Whether the last one may be taken out too (a preset not saved yet).</param>
/// <param name="leadStays">The lead stays: the task is under way, and who leads it knows everything so far.</param>
public class CrewDraft(AppStore root, Crew crew, bool emptiable = false, bool leadStays = false) : Observable
{
    /// <summary>What a row of the team shows.</summary>
    /// <param name="Note">What they do, or why they cannot work now (<paramref name="Out"/>).</param>
    /// <param name="Asks">An Agent itself, that is told here what it is there for.</param>
    /// <param name="Clones">How many of them work at once; null where that is not chosen.</param>
    public sealed record Row(One Who, Person Person, string Note, bool Out, bool Asks, bool Leads, bool MayLead, int? Clones, int MostClones, bool Removable);

    public virtual Crew Crew { get; protected set => Set(ref field, value); } = crew;

    public void Take(Crew crew) => Crew = root.Settled(crew);

    /// <summary>Add <paramref name="one"/>, or take them out when in it. At least one stays.</summary>
    public void Toggle(One one)
    {
        if (!Crew.Has(one) || Removable(one)) Crew = root.Toggled(one, Crew);
    }

    /// <summary>Add all of <paramref name="people"/> who are not in it. Those who are stay as they are.</summary>
    public void Add(IEnumerable<One> people) => Take(Crew with { Seats = [.. Crew.Seats, .. people.Where(one => !Crew.Has(one)).Select(one => new Seat(one))] });

    /// <summary>Take all of <paramref name="people"/> out, but for who has to stay: a lead who cannot change, and one where the team may not be empty.</summary>
    public void Remove(IEnumerable<One> people)
    {
        var leaving = people.Where(one => !(leadStays && one == Crew.Lead)).ToHashSet();
        Many<Seat> staying = [.. Crew.Seats.Where(s => !leaving.Contains(s.Who))];
        Take(Crew with { Seats = staying.Count > 0 || emptiable ? staying : [.. Crew.People.Take(1)] });
    }

    public void Lead(One one)
    {
        if (!leadStays && root.CanLead(one)) Take(Crew with { Lead = one });
    }

    public void Clones(One one, int count) => Change(one, s => s with { Clones = Math.Clamp(count, 1, Most) });
    public void Job(One one, string job) => Change(one, s => s with { Job = job });

    private void Change(One one, Func<Seat, Seat> change) => Take(Crew with { Seats = [.. Crew.Seats.Select(s => s.Who == one ? change(s) : s)] });

    private int Most => (root.Setup ?? Setup.Empty).MostClones;
    private bool Removable(One one) => (emptiable || Crew.Seats.Count > 1) && !(leadStays && one == Crew.Lead);

    /// <summary>What is wrong with who leads it; null when nothing is, or when that cannot be changed here.</summary>
    public string? LeadProblem => leadStays ? null : root.LeadProblem(Crew);

    /// <summary><see cref="LeadProblem"/> as the team itself says it; null where the page has it from the server.</summary>
    public virtual string? LeadNote => Crew.Sessions > 1 ? LeadProblem : null;

    /// <summary>Everyone, the lead first.</summary>
    public IEnumerable<Row> Rows
    {
        get
        {
            var team = Crew.Sessions > 1;
            return Crew.People.Select(s =>
            {
                var (person, why, leads) = (root.Person(s.Who), root.Unavailable(s.Who), s.Who == Crew.Lead);
                return new Row(s.Who, person, why ?? root.Duty(s.Who), why is not null, Asks: person.AgentKind is not null && team && !leads, leads && team,
                    MayLead: team && !leads && !leadStays && root.CanLead(s.Who), team && !leads ? s.Clones : null, Most, Removable(s.Who));
            });
        }
    }
}
