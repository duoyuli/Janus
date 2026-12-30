using Janus.Base;
using Janus.Wire;

namespace Janus.State;

/// <summary>Everyone who may be picked, to search by name or by what they do: the Agents, then the digital employees most at work lately, the rest once asked for.</summary>
/// <param name="picked">Whether they are picked now.</param>
/// <param name="leads">Only those who can lead.</param>
public sealed class PeopleSearch(AppStore root, Func<One, bool> picked, bool leads = false) : Observable
{
    /// <summary>How many digital employees show before 「其余」.</summary>
    internal const int First = 6;

    /// <summary>One to pick: what they do, or why they cannot be picked now. One picked can still be let go.</summary>
    public sealed record Row(One Who, Person Person, string Detail, bool On, bool Enabled);

    /// <summary>What shows of the list. <paramref name="Rest"/>: how many digital employees are not shown.</summary>
    public sealed record Found(Many<Row> Agents, string EmployeesTitle, Many<Row> Employees, int Rest, string? Nobody);

    /// <summary>What a list says that has nobody to pick from.</summary>
    public static string NoAgent => L.Text("还没有能选的人，先在设置里接入一个 Agent。");

    public string Query { get; set => Set(ref field, value); } = "";

    /// <summary>The rest was asked for.</summary>
    public bool All { get; set => Set(ref field, value); }

    private IEnumerable<One> Agents => (root.Setup ?? Setup.Empty).Agents.Select(a => new One(One.Kind.Agent, a["id"].Str));
    private IEnumerable<One> Employees => root.Staff.Select(e => new One(One.Kind.Employee, e.Id));

    /// <summary>Whether there are so many that they are worth searching.</summary>
    public bool Searchable => Agents.Count() + Employees.Count() > First;

    public Found Now
    {
        get
        {
            var words = Query.Trim();
            List<One> Match(IEnumerable<One> people) => [.. people.Where(one => (!leads || root.CanLead(one)) && (words.Length == 0 || root.Found(one, words)))];
            var (agents, employees) = (Match(Agents), Match(Employees));
            var shown = All || words.Length > 0 ? employees.Count : Math.Min(First, employees.Count);
            return new([.. agents.Select(Of)], employees.Count > First && words.Length == 0 ? L.Text("常用的数字员工") : L.Text("数字员工"), [.. employees.Take(shown).Select(Of)], employees.Count - shown,
                agents.Count + employees.Count > 0 ? null : words.Length == 0 ? NoAgent : L.Text("没有这样的人。"));
        }
    }

    private Row Of(One one)
    {
        var (why, on) = (root.Unavailable(one), picked(one));
        return new(one, root.Person(one), why ?? root.Duty(one), on, why is null || on);
    }
}
