using System.Globalization;
using Janus.Base;
using Janus.Wire;

namespace Janus.State;

/// <summary>Everyone who may be picked, to search by name or by what they do: the Agents, then the digital employees most at work lately, the rest once asked for.</summary>
/// <param name="picked">Whether they are picked now.</param>
/// <param name="leads">Only those who can lead.</param>
public class PeopleSearch(AppStore root, Func<One, bool> picked, bool leads = false) : Observable
{
    /// <summary>How many digital employees show before 「其余」.</summary>
    internal const int First = 6;

    /// <summary>One to pick: what they do, or why they cannot be picked now. One picked can still be let go.</summary>
    public sealed record Row(One Who, Person Person, string Detail, bool On, bool Enabled);

    /// <summary>Digital employees under a heading.</summary>
    /// <param name="Group">The group they are, to take as one; null where there is no taking them together.</param>
    /// <param name="Whole">All of that group who can work are picked.</param>
    public sealed record Part(string Title, Many<Row> People, string? Group = null, bool Whole = false);

    /// <summary>What shows of the list. <paramref name="Rest"/>: how many digital employees are not shown.</summary>
    public sealed record Found(Many<Row> Agents, Many<Part> Parts, int Rest, string? Nobody)
    {
        /// <summary>Everyone, as they stand in the list.</summary>
        public IEnumerable<Row> Everyone => Agents.Concat(Parts.SelectMany(p => p.People));
    }

    /// <summary>What a list says that has nobody to pick from.</summary>
    public static string NoAgent => L.Text("还没有能选的人，先在设置里接入一个 Agent。");

    public string Query { get; set => Set(ref field, value); } = "";

    /// <summary>The rest was asked for.</summary>
    public bool All { get; set => Set(ref field, value); }

    private IEnumerable<One> Agents => (root.Setup ?? Setup.Empty).Agents.Select(a => new One(One.Kind.Agent, a["id"].Str));
    /// <summary>The digital employees it is about.</summary>
    protected virtual IEnumerable<One> Employees => root.Staff.Select(e => new One(One.Kind.Employee, e.Id));

    /// <summary>Whether there are so many that they are worth searching.</summary>
    public bool Searchable => Agents.Count() + Employees.Count() > First;

    public Found Now
    {
        get
        {
            var words = Query.Trim();
            var agents = Match(Agents, words);
            var (parts, rest) = Listed(words);
            return new(agents, parts, rest, agents.Count + parts.Count > 0 ? null : words.Length == 0 ? NoAgent : L.Text("没有这样的人。"));
        }
    }

    /// <summary>The digital employees that <paramref name="words"/> find, under their headings, and how many more there are.</summary>
    protected virtual (Many<Part> Parts, int More) Listed(string words)
    {
        var found = Match(Employees, words);
        if (found.Count == 0) return ([], 0);
        var shown = All || words.Length > 0 ? found.Count : Math.Min(First, found.Count);
        return ([new(found.Count > First && words.Length == 0 ? L.Text("常用的数字员工") : L.Text("数字员工"), [.. found.Take(shown)])], found.Count - shown);
    }

    protected Many<Row> Match(IEnumerable<One> people, string words) => [.. people.Where(one => (!leads || root.CanLead(one)) && (words.Length == 0 || root.Found(one, words))).Select(Of)];

    private Row Of(One one)
    {
        var (why, on) = (root.Unavailable(one), picked(one));
        return new(one, root.Person(one), why ?? root.Duty(one), on, why is null || on);
    }
}

/// <summary>Everyone who may join a team: the Agents, then the digital employees by group, each group to take as one. Those of the fixed group (「对话」) talk with the person alone and are not among
/// them.</summary>
public sealed class CrewSearch(AppStore root, CrewDraft draft) : PeopleSearch(root, one => draft.Crew.Has(one))
{
    private readonly AppStore root = root;

    /// <summary>The groups with anyone in them, those in no group last.</summary>
    private IEnumerable<(EmployeeGroup Group, Many<One> People)> Groups => (root.Setup ?? Setup.Empty).Groups.Where(g => !g.Fixed).OrderBy(g => g.Name.Length == 0)
        .Select(g => (Group: g, People: Members(g))).Where(g => g.People.Count > 0);

    private Many<One> Members(EmployeeGroup group) => [.. group.Employees.Where(id => root.Employee(id) is { Archived: false }).Select(id => new One(One.Kind.Employee, id))];

    protected override IEnumerable<One> Employees => Groups.SelectMany(g => g.People);

    protected override (Many<Part> Parts, int More) Listed(string words)
    {
        List<Part> parts = [];
        foreach (var (group, people) in Groups)
        {
            var named = CultureInfo.CurrentCulture.CompareInfo.IndexOf(group.Title, words, CompareOptions.IgnoreCase) >= 0;
            var found = Match(people, named ? "" : words);
            // Part of a group is not taken as the group, and one nobody of whom can work is not taken at all.
            var together = group.Name.Length > 0 && found.Count == people.Count && people.Any(Works);
            if (found.Count > 0) parts.Add(new(group.Title, found, together ? group.Name : null, together && Whole(people)));
        }
        return ([.. parts], 0);
    }

    private bool Works(One one) => root.Unavailable(one) is null;
    private bool Whole(IEnumerable<One> people) => people.Where(Works).All(draft.Crew.Has);

    /// <summary>Add everyone of <paramref name="group"/> who can work, or take the group out when they are all in.</summary>
    public void Turn(string group)
    {
        if (Groups.FirstOrDefault(g => g.Group.Name == group).People is not { } people) return;
        if (Whole(people)) draft.Remove(people);
        else draft.Add(people.Where(Works));
    }
}
