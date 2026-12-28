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

    /// <summary><paramref name="crew"/> with a lead who is in it and can lead (null when no one can), working alone. Whoever leads is kept while they can; otherwise the first of those the server says
    /// can takes it over.</summary>
    public Crew Settled(Crew crew)
    {
        var lead = crew.Lead is { } had && crew.Has(had) && CanLead(had) ? had : Known.Leads.FirstOrDefault(crew.Has);
        return crew with { Lead = lead, Seats = [.. crew.Seats.Select(s => s.Who == lead ? s with { Clones = 1 } : s)] };
    }

    /// <summary>What work goes to with <paramref name="crew"/>: the preset itself when it is one unchanged, the one person when it is one, else the team.</summary>
    public Who WhoOf(Crew crew) => crew.Sessions == 1 ? new Who.Single(crew.Seats[0].Who)
        : crew.Preset is { } id && Preset(id) is { } saved && saved.Crew.Same(crew) ? new Who.Preset(id) : new Who.Team(crew);

    // MARK: Starting something with them

    /// <summary>What starts work from other pages; null while nothing does, and what needs it is not offered.</summary>
    public IStartsWork? StartsWork { get; set; }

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
        await (Screen is Screen.Start && !ShowingSettings ? starts.Recruit(one) : starts.Chat(one));
    }

    // MARK: Settings › 数字员工和团队

    public enum PeoplePane { Employees, Presets }

    /// <summary>What that page shows: the digital employees, or the team presets.</summary>
    public PeoplePane SettingsPeople { get; set => Set(ref field, value); }

    /// <summary>The digital employee it shows; null for the first in the list.</summary>
    public string? SettingsEmployee { get; set => Set(ref field, value); }

    /// <summary>Show digital employee <paramref name="id"/> where it is changed.</summary>
    public void EditEmployee(string id)
    {
        (SettingsPeople, SettingsEmployee) = (PeoplePane.Employees, id);
        OpenSettings();
    }

    public void OpenPresets()
    {
        SettingsPeople = PeoplePane.Presets;
        OpenSettings();
    }
}
