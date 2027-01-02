using Janus.Base;

namespace Janus.Wire;

/// <summary>One who works: a digital employee, or an Agent itself.</summary>
public sealed record One(One.Kind What, string Id)
{
    public enum Kind { Employee, Agent }

    public static One? Of(Json j) => j["employee"].String is { } employee ? new(Kind.Employee, employee) : j["agent"].String is { } agent ? new(Kind.Agent, agent) : null;

    /// <summary>The Agent itself <paramref name="j"/> names; null for anything else.</summary>
    public static One? AgentOf(Json j) => j["agent"].String is { } agent ? new(Kind.Agent, agent) : null;

    public Json Json => Json.Of((What == Kind.Employee ? "employee" : "agent", Id));
}

/// <summary>Who a piece of work goes to: one person, a preset, or a team put together for it (`backend/crates/janus-model/src/who.rs`).</summary>
public abstract record Who
{
    private Who() { }
    public sealed record Single(One One) : Who;
    public sealed record Preset(string Id) : Who;
    public sealed record Team(Crew Crew) : Who;

    public static Who? Of(Json j) => One.Of(j) is { } one ? new Single(one) : j["preset"].String is { } preset ? new Preset(preset)
        : j["team"].IsNull ? null : new Team(Crew.Of(j["team"]));

    /// <summary><paramref name="one"/> alone; null for nobody.</summary>
    public static Who? Alone(One? one) => one is null ? null : new Single(one);

    public Json Json => this switch
    {
        Single(var one) => one.Json,
        Preset(var id) => Json.Of(("preset", id)),
        Team(var crew) => Json.Of(("team", crew.Json)),
        _ => Json.Null,
    };
}

/// <summary>Something in the way, as the server words it, with the button and the settings pane that fix it.</summary>
public sealed record Fix(string Text, string? Action, string? Tab)
{
    public static Fix Of(Json j) => new(j["text"].Str, j["action"].String, j["tab"].String);
}

/// <summary>A digital employee (`backend/crates/janus-library/src/employee/mod.rs`, `Employee`).</summary>
public sealed class Employee(Json j) : Served(j)
{
    public string Id { get; } = j["id"].Str;
    public string Name { get; } = j["name"].Str;
    /// <summary>What it is responsible for.</summary>
    public string Duty { get; } = j["duty"].Str;
    /// <summary>Its face.</summary>
    public Person Person { get; } = new(j["id"].Str, j["name"].Str, j["hue"].Named(Hue.Grey), j["avatar"].Str.Length > 0, null);
    /// <summary>Out of use: in no picker, kept with its history.</summary>
    public bool Archived { get; } = j["archived"].Truthy;
    /// <summary>Why it cannot run now, as the server says; null when it can.</summary>
    public string? Unavailable { get; } = j["unavailable"].String;
    /// <summary>Why it cannot lead a team; null when it can.</summary>
    public string? LeadNote { get; } = j["leadNote"].String;
    /// <summary>Its name in the other language, for a default one the person gave no name; null for everyone else.</summary>
    public string? OtherName { get; } = j["otherName"].String;
    /// <summary>The group it is listed under; empty for none.</summary>
    public string Group { get; } = j["group"].Str;
    /// <summary>Whether it may lead a team.</summary>
    public bool Lead { get; } = j["lead"].Truthy;
    /// <summary>The hash of its picture; empty shows a silhouette in its color.</summary>
    public string Avatar { get; } = j["avatar"].Str;
    /// <summary>What keeps it from being deleted: where it is used, and what to do; null when nothing does.</summary>
    public Problem? InUse { get; } = Problem.Of(j["inUse"]);
    /// <summary>One of the default ones that always stay (「老友」「招聘顾问」「项目主控」): it is not deleted, archived or put in another group.</summary>
    public bool Fixed { get; } = j["fixed"].Truthy;
    /// <summary>In no team preset.</summary>
    public bool Spare { get; } = j["spare"].Truthy;
    /// <summary>Used before, and not lately.</summary>
    public bool Idle { get; } = j["usage"]["idle"].Truthy;
    /// <summary>When it last worked, in words.</summary>
    public string LastUsed { get; } = j["usage"]["last"].Str;
    /// <summary>How much it did, in words.</summary>
    public string Usage { get; } = j["usage"]["line"].Str;
    /// <summary>The presets it is in.</summary>
    public Many<string> Presets { get; } = [.. j["presets"].Array.Select(p => p["id"].Str)];
}

/// <summary>A folder, the Agent its work goes to by default, and what everyone working in it is given
/// (`backend/crates/janus-library/src/project.rs`).</summary>
public sealed class Project(Json j) : Served(j)
{
    public string Id { get; } = j["id"].Str;
    public string Name { get; } = j["name"].Str;
    public string Path { get; } = j["path"].Str;
    /// <summary>The Agent its work goes to where nobody else is picked; null while none was chosen.</summary>
    public One? Who { get; } = One.AgentOf(j["who"]);
    /// <summary>What it is called.</summary>
    public string WhoName { get; } = j["whoName"].Str;
    /// <summary>What everyone working in it is given to read first.</summary>
    public string SharedContext { get; } = j["sharedContext"].Str;
    /// <summary>Its sessions get 「关于你」.</summary>
    public bool AboutYou { get; } = j["aboutYou"].Truthy;
    /// <summary>Its consolidations read the commits of its repository.</summary>
    public bool ReadCommits { get; } = j["readCommits"].Truthy;
    /// <summary>Who tidies its memory; null follows `Who`.</summary>
    public One? Keeper { get; } = One.Of(j["keeper"]);
    /// <summary>What keeps its work from starting, with what fixes each.</summary>
    public Many<Fix> Problems { get; } = [.. j["problems"].Array.Select(Fix.Of)];

    /// <summary>What saving it as it is sends (`POST /api/setup/projects`).</summary>
    public Json Body => Json.Of(("id", Id), ("name", Name), ("path", Path), ("who", Who?.Json ?? Json.Null), ("sharedContext", SharedContext), ("aboutYou", AboutYou),
        ("readCommits", ReadCommits), ("keeper", Keeper?.Json ?? Json.Null));
}

/// <summary>What a folder is to a project (`GET /api/projects/inspect`): whether it is there, a Git repository, on which branch.</summary>
public sealed record FolderFound(bool Exists, bool Git, string? Branch, string Text)
{
    public static FolderFound Of(Json j) => new(j["exists"].Truthy, j["git"].Truthy, j["branch"].String, j["text"].Str);
}

/// <summary>A team kept to be used again, in any project (`backend/crates/janus-library/src/preset.rs`).</summary>
public sealed class Preset(Json j) : Served(j)
{
    public string Id { get; } = j["id"].Str;
    public string Name { get; } = j["name"].Str;
    /// <summary>How many are in it and who leads, in words.</summary>
    public string Line { get; } = j["line"].Str;
    public Crew Crew { get; } = Crew.Of(j);
    /// <summary>What keeps it from working, with what fixes each.</summary>
    public Many<Fix> Problems { get; } = [.. j["problems"].Array.Select(Fix.Of)];
    /// <summary>What deleting it does.</summary>
    public string DeleteNote { get; } = j["deleteNote"].Str;
}

/// <summary>A group digital employees are listed under, with who is in it, those most at work lately first; "" for those in none.</summary>
/// <param name="Title">What it is called in the person's language.</param>
/// <param name="Fixed">It comes first and keeps its name, and nobody of it joins a team.</param>
public sealed record EmployeeGroup(string Name, string Title, Many<string> Employees, bool Fixed);

/// <summary>The way straight into a new chat with 项目主控 in a project, in the server's words: what it does, and what a menu calls it.</summary>
public sealed record ProjectHub(string Employee, string Line, string Talk)
{
    /// <summary>Null when there is no such one, or it is archived.</summary>
    public static ProjectHub? Of(Json j) => j["employee"].String is { } id ? new(id, j["line"].Str, j["talk"].Str) : null;
}

/// <summary>The setup objects (`GET /api/setup`).</summary>
public sealed class Setup(Json j) : Served(j)
{
    public static readonly Setup Empty = new(Json.Null);

    /// <summary>What the person gives their own agent to have it set Janus up (`byAgent`).</summary>
    public string SetupLine { get; } = j["byAgent"]["prompt"].Str;
    public Many<Json> Agents { get; } = [.. j["agents"].Array];
    public Many<Employee> Employees { get; } = [.. j["employees"].Array.Select(e => new Employee(e))];
    /// <summary>The groups they are listed under, in the server's order.</summary>
    public Many<EmployeeGroup> Groups { get; } = [.. j["employeeGroups"].Array.Select(g => new EmployeeGroup(g["group"].Str, g["title"].Str, [.. g["employees"].Strings], g["fixed"].Truthy))];
    /// <summary>项目主控, for the ways straight into a chat with it; null once it is archived or gone.</summary>
    public ProjectHub? ProjectHub { get; } = ProjectHub.Of(j["projectHub"]);
    public Many<Project> Projects { get; } = [.. j["projects"].Array.Select(p => new Project(p))];
    public Many<Preset> Presets { get; } = [.. j["presets"].Array.Select(p => new Preset(p))];
    /// <summary>How long a project's shared context may be, in characters.</summary>
    public int SharedContextLimit { get; } = j["limits"]["sharedContext"].Int ?? int.MaxValue;
    /// <summary>The Agent a new project starts with and a temporary chat goes to where nothing says otherwise; null while no Agent can work.</summary>
    public One? DefaultWho { get; } = One.AgentOf(j["defaultWho"]);
    /// <summary>The project work starts in until the person picks one: not the first of their list, which moving one would change. Null without any.</summary>
    public string? DefaultProject { get; } = j["defaultProject"].String;
    /// <summary>Who can lead a team, in the order they take over one that has no lead.</summary>
    public Many<One> Leads { get; } = [.. j["leads"].Array.Select(One.Of).OfType<One>()];
    /// <summary>How many of one person may work at once.</summary>
    public int MostClones { get; } = j["limits"]["clones"].Int ?? 1;
}
