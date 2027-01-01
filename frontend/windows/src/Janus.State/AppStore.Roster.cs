using System.Globalization;
using Janus.Base;
using Janus.Wire;

namespace Janus.State;

/// <summary>Who can do a piece of work, looked up by who they are: the Agents themselves and the digital employees, as `GET /api/setup` says each can.</summary>
public sealed partial class AppStore
{
    public Person Person(One one) => one.What == One.Kind.Employee ? Employee(one.Id)?.Person ?? new(one.Id, L.Text("已删除的数字员工"), Hue.Grey, false, null)
        : Agent(one.Id) is { } agent ? new(one.Id, agent["name"].Str, Hue.Grey, false, agent["kind"].Str) : new(one.Id, L.Text("已删除的 Agent"), Hue.Grey, false, "");

    /// <summary>What they are for, under their name.</summary>
    public string Duty(One one) => one.What == One.Kind.Employee ? Employee(one.Id)?.Duty ?? ""
        : Agent(one.Id) is null || CanLead(one) ? L.Text("Agent 本身，不带额外指令") : L.Text("Agent 本身，不能当负责人");

    /// <summary>Why they can't work now; null when they can.</summary>
    public string? Unavailable(One one) => one.What == One.Kind.Employee ? Employee(one.Id) is { } employee ? employee.Unavailable : L.Text("已删除")
        : Agent(one.Id) is { } agent ? agent["unavailable"].String : L.Text("已删除");

    public bool CanLead(One one) => Known.Leads.Contains(one);

    /// <summary>Whether searching for <paramref name="words"/> finds them: by their name, in either language, or their duty.</summary>
    public bool Found(One one, string words) => new[] { Person(one).Name, one.What == One.Kind.Employee ? Employee(one.Id)?.OtherName ?? "" : "", Duty(one) }
        .Any(said => CultureInfo.CurrentCulture.CompareInfo.IndexOf(said, words, CompareOptions.IgnoreCase) >= 0);

    /// <summary>The digital employees that take work, in the server's order (the ones most at work lately first).</summary>
    public IEnumerable<Employee> Staff => Known.Employees.Where(e => !e.Archived);

    /// <summary>The team <paramref name="who"/> is; null for one person, and for a preset that is gone.</summary>
    public Crew? CrewOf(Who who) => who switch
    {
        Who.Preset(var id) => Preset(id)?.Crew,
        Who.Team(var crew) => crew,
        _ => null,
    };

    /// <summary>Everyone <paramref name="who"/> is, the lead first, each once.</summary>
    public Many<Person> People(Who who) => who is Who.Single(var one) ? [Person(one)] : [.. (CrewOf(who)?.People ?? []).Select(s => Person(s.Who))];

    /// <summary>What <paramref name="who"/> is called: one person's name, a preset's, or a team put together.</summary>
    public string Name(Who who) => who switch
    {
        Who.Single(var one) => Person(one).Name,
        Who.Preset(var id) => Preset(id)?.Name ?? L.Text("已删除的预设"),
        Who.Team({ Preset: { } id }) when Preset(id) is { } from => L.Text($"{from.Name}（改过）"),
        _ => L.Text("临时队伍"),
    };

    // MARK: A team as it is put together

    /// <summary><paramref name="crew"/> with <paramref name="one"/> added, or taken out when in it.</summary>
    public Crew Toggled(One one, Crew crew) =>
        Settled(crew with { Seats = crew.Has(one) ? [.. crew.Seats.Where(s => s.Who != one)] : [.. crew.Seats, new Seat(one)] });

    /// <summary><paramref name="crew"/> with a lead who is in it, working alone; null when there was none and no one can. Whoever leads is kept while they are in it, also when they can lead no more:
    /// who takes their place is the person's to say (<see cref="LeadProblem"/>). Once they are out of it, the first of those the server says can takes it over. One person leads nobody: who leads is open
    /// again when others join.</summary>
    public Crew Settled(Crew crew)
    {
        var lead = crew.Lead is { } had && crew.Has(had) && (crew.Seats.Count > 1 || CanLead(had)) ? had : Known.Leads.FirstOrDefault(crew.Has);
        return crew with { Lead = lead, Seats = [.. crew.Seats.Select(s => s.Who == lead ? s with { Clones = 1 } : s)] };
    }

    /// <summary>Why no work can go to <paramref name="crew"/> under its lead, and who could lead instead; null when it can.</summary>
    public string? LeadProblem(Crew crew)
    {
        if (crew.Lead is not { } lead) return L.Text("队伍里要有一位能当负责人的");
        if (CanLead(lead)) return null;
        var name = Person(lead).Name;
        if (Known.Leads.FirstOrDefault(crew.Has) is { } other) return L.Text($"{name} 不能当负责人，可以把 {Person(other).Name} 设为负责人");
        return Known.Leads is [var any, ..] ? L.Text($"{name} 不能当负责人，要加一位能当的，比如 {Person(any).Name}") : L.Text($"{name} 不能当负责人，要加一位能当的");
    }

    /// <summary>What work goes to with <paramref name="crew"/>: the preset itself when it is one unchanged, the one person when it is one, else the team.</summary>
    public Who WhoOf(Crew crew) => crew.Sessions == 1 ? new Who.Single(crew.Seats[0].Who)
        : crew.Preset is { } id && Preset(id) is { } saved && saved.Crew.Same(crew) ? new Who.Preset(id) : new Who.Team(crew);

    // MARK: Starting something with them

    /// <summary>What starts work from other pages; null while nothing does, and what needs it is not offered.</summary>
    public IStartsWork? StartsWork { get; set; }

    /// <summary>项目主控, to talk with in a project; null when it is not there, or nothing starts work.</summary>
    public ProjectHub? ProjectHub => StartsWork is null ? null : Setup?.ProjectHub;

    /// <summary>Show the start page set to a chat with <paramref name="projectHub"/> in <paramref name="project"/>: nothing starts before the first words.</summary>
    public void Talk(ProjectHub projectHub, string project) => StartsWork?.Prepare(new Who.Single(new(One.Kind.Employee, projectHub.Employee)), project);

    /// <summary>The default digital employee who designs others in a chat (`backend/crates/janus-assets/employees/recruiter.md`).</summary>
    public const string Recruiter = "recruiter";

    /// <summary>Whether 招聘顾问 is there to ask when nobody suits.</summary>
    public bool OffersRecruiter => StartsWork is not null && Employee(Recruiter) is { Archived: false };

    /// <summary>Talk with 招聘顾问 about who is needed; it proposes the digital employees it designs, which the chat shows for the person to create. Without an Agent it opens the employee to pick
    /// one.</summary>
    public async Task ChatWithRecruiter()
    {
        if (StartsWork is not { } starts || Employee(Recruiter) is not { } recruiter) return;
        if (recruiter.Unavailable is { } why)
        {
            Show(why);
            EditEmployee(recruiter.Id);
            return;
        }
        var one = new One(One.Kind.Employee, recruiter.Id);
        await FromSheet(() => _ = Screen is Screen.Start && !ShowingSettings ? starts.Recruit(one) : starts.Chat(one));
    }
}
