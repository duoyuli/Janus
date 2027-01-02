using Janus.Base;
using Janus.Wire;

namespace Janus.State;

/// <summary>What is about to start: where, who does it, what was written, and what the server says of it (`POST /api/start/draft`).</summary>
public sealed class StartStore(AppStore root, RecordStore records) : Observable, IStartsWork
{
    /// <summary>How long it waits for the next change before it asks the server: every letter of what someone is there for is one.</summary>
    private static readonly TimeSpan Pause = TimeSpan.FromMilliseconds(60);

    private const string LastProject = "janus.startProject", LastChat = "janus.lastChat";

    private readonly Defaults defaults = root.Services.Defaults;
    /// <summary>The page it is on: it sets the project, or lets one be picked.</summary>
    private StartPlace place = StartPlace.Anywhere;
    private string? project = root.Services.Defaults.String(LastProject);
    private bool loose;
    /// <summary>Who was picked for this once; null follows the project.</summary>
    private Who? picked;
    private Json controls = Json.Of();
    /// <summary>Who stands in for an Agent out of quota, by Agent, as the person settled it; null leaves it to what the server suggests.</summary>
    private Json? swap;
    /// <summary>The chat with 招聘顾问 opened from here, and what was being put together: who it creates can join that.</summary>
    private (string Chat, StartPlace Place, string? Project, Who? Who)? recruiting;
    /// <summary>What <see cref="Draft"/> was said of.</summary>
    private Json? drafted;
    private int picks;
    /// <summary>How everything else stood when the server was last asked for it.</summary>
    private Many<(string, string, bool)> others = [];

    public string Text
    {
        get;
        set
        {
            if (!Set(ref field, value)) return;
            Suggestions.For(value);
            Suggest();
        }
    } = "";

    /// <summary>What the page offers for what is written: the files of the project after `@`.</summary>
    public SuggestionList Suggestions => field ??= new(row =>
    {
        Suggestions.Stand(new(row.Completion, row.Caret));
        Text = row.Completion;
    });
    /// <summary>The pictures that go with it.</summary>
    public Many<Attachment> Images { get; set => Set(ref field, value); } = [];
    /// <summary>What the server says of what is picked.</summary>
    public StartDraft? Draft { get; private set => Set(ref field, value); }
    public bool Starting { get; private set => Set(ref field, value); }
    /// <summary>Whether a team takes what was not committed into its copy.</summary>
    public bool Carry { get; set => Set(ref field, value); } = true;

    /// <summary>Told when where it starts, who does it or how was picked.</summary>
    public void Picked()
    {
        Tell();
        Team.Moved();
        // Another project's files are others.
        if (Project?.Id != offeredIn) Suggest();
        _ = ReadSoon();
    }

    /// <summary>Ask the server again when what else is at work changed: where this one works depends on it.</summary>
    public void OthersMoved()
    {
        Many<(string, string, bool)> now = [.. root.Sidebar.Projects.SelectMany(p => p.Records).Select(r => (r.Id, r.Label.Text, r.AtWork))];
        if (now.Equals(others)) return;
        others = now;
        _ = ReadSoon();
    }

    /// <summary>How long the person has stopped writing before it is asked what is offered.</summary>
    internal TimeSpan Writing { get; init; } = TimeSpan.FromMilliseconds(120);

    /// <summary>The project they are of.</summary>
    private string? offeredIn;

    /// <summary>Ask what is offered for what is written, once the person stops: files of the project, so nothing without one.</summary>
    private async void Suggest()
    {
        var (text, from) = (Text, Project?.Id);
        if (from != offeredIn) Suggestions.Clear();
        offeredIn = from;
        if (from is null || text.Length == 0) return;
        await Task.Delay(Writing);
        if (text != Text || from != Project?.Id) return;
        var (before, after) = Suggestions.Cut;
        try
        {
            var said = await root.Api.Post("/api/start/suggest", Json.Of(("project", from), ("draft", before), ("after", after)));
            if (from == Project?.Id) Suggestions.Take(Wire.Suggestions.Of(said, before, after));
        }
        catch (ApiException)
        {
            // Nothing is offered; the words go all the same.
            if (from == Project?.Id) Suggestions.Unsaid(text);
        }
    }

    private async Task ReadSoon()
    {
        var mine = ++picks;
        await Task.Delay(Pause);
        if (mine == picks) await ReadDraft();
    }

    /// <summary>Where it starts; null for a temporary chat.</summary>
    public Project? Project => place.Loose ? null : place.ProjectId is { } set ? root.Project(set) : loose ? null
        : (project is { } last ? root.Project(last) : null) ?? (root.Setup?.DefaultProject is { } first ? root.Project(first) : null);

    /// <summary>Who it goes to: who was picked while they are still there, else the project's Agent; a temporary chat's, whoever the last was with.</summary>
    public Who? Who
    {
        get
        {
            if (Project is { } project) return picked is { } who && There(who) ? who : Who.Alone(project.Who);
            if (picked is Who.Single one && There(one)) return one;
            var last = defaults.String(LastChat)?.Split(':', 2) is [var kind, var id] ? new Who.Single(new(kind == "agent" ? One.Kind.Agent : One.Kind.Employee, id)) : null;
            return last is not null && There(last) && (last.One.What == One.Kind.Agent || root.Employee(last.One.Id)?.Unavailable is null) ? last
                : Who.Alone(root.Setup?.DefaultWho);
        }
    }

    private bool There(Who who) => who switch
    {
        Who.Single({ What: One.Kind.Agent, Id: var id }) => root.Agent(id) is not null,
        Who.Single({ Id: var id }) => root.Employee(id) is { Archived: false },
        Who.Preset(var id) => root.Preset(id) is not null,
        Who.Team(var crew) => crew.Seats.Count > 0,
        _ => false,
    };

    // MARK: The team, changed in place

    /// <summary>Those it goes to, as a team to add to and take from. What is changed in it is who was picked.</summary>
    public StartCrew Team => field ??= new(root, this);

    /// <summary>What <see cref="Team"/> is: a preset's people with the preset they are from, one person as a team of one.</summary>
    internal Crew Crew => Who switch
    {
        Who.Preset(var id) when root.Preset(id) is { } preset => preset.Crew with { Preset = id },
        Who.Team(var crew) => crew,
        Who.Single(var one) => root.Settled(new(null, [new(one)])),
        _ => Crew.Empty,
    };

    /// <summary>The preset the team is, or was before it was changed for this once.</summary>
    public Preset? From => Crew.Preset is { } id ? root.Preset(id) : null;

    /// <summary>It is not as that preset has it.</summary>
    public bool Altered => From is { } preset && !preset.Crew.Same(Crew);

    /// <summary>It can be a preset as it stands: several, one of whom leads.</summary>
    public bool Keepable => Crew.Sessions > 1 && root.LeadProblem(Crew) is null;

    internal void PickCrew(Crew crew)
    {
        // Who stands in was settled for the Agents these people are on: another lead or a word on what someone is there for changes none of that.
        var settled = crew.Seats.Select(s => s.Who).ToHashSet().SetEquals(Crew.Seats.Select(s => s.Who)) ? swap : null;
        Afresh();
        (picked, swap) = (root.WhoOf(crew), settled);
        Picked();
    }

    /// <summary>Start a team put together for this once from whoever is picked now: a preset's people stay, and are that preset no longer. One person is a team once another joins.</summary>
    public void Gather()
    {
        if (Who is Who.Preset or Who.Team) PickCrew(Crew with { Preset = null });
    }

    /// <summary>The preset again, as it is saved.</summary>
    public void Undo()
    {
        if (From is { } preset) PickWho(new Who.Preset(preset.Id));
    }

    /// <summary>Save what was changed here in the preset it came from.</summary>
    public async Task UpdatePreset()
    {
        if (From is { } preset && Keepable && await root.SavePreset(preset.Id, preset.Name, Crew) is { } id) Kept(id);
    }

    /// <summary>Name the team to keep it as a new preset.</summary>
    public void Keep() => root.Show(new PresetSheet("", "", Crew with { Preset = null }, Kept));

    /// <summary>Preset <paramref name="id"/> was saved: work goes to it from here on, unless other people were put in one of the two meanwhile.</summary>
    private void Kept(string id)
    {
        if (Who is not Who.Team(var now) || root.Preset(id)?.Crew.Same(now) != true) return;
        picked = new Who.Preset(id);
        Picked();
    }

    /// <summary>The page shows <paramref name="to"/>. What was written stays; who it goes to follows the project again.</summary>
    public void Enter(StartPlace to)
    {
        if (to != place)
        {
            place = to;
            Afresh();
        }
        Picked();
    }

    /// <summary>Work in project <paramref name="id"/>, or in none.</summary>
    public void PickProject(string? id)
    {
        if (id is not null) defaults.Set(LastProject, project = id);
        loose = id is null;
        Afresh();
        Picked();
    }

    public void PickWho(Who who)
    {
        if (who is Who.Single(var one) && Project is null) Remember(one);
        Afresh();
        picked = who;
        Picked();
    }

    private void Remember(One one) => defaults.Set(LastChat, $"{(one.What == One.Kind.Agent ? "agent" : "employee")}:{one.Id}");

    public void PickControl(string id, string value)
    {
        controls = controls.With(id, value);
        Picked();
    }

    /// <summary>Whether another stands in for <paramref name="out"/>'s Agent this once.</summary>
    public bool Swapped(StartDraft.OutOfQuota @out) => Draft?.Swap[@out.Agent].String is not null;

    /// <summary>Have the other one stand in, or stay on the person's own Agent after all.</summary>
    public void TurnSwap(StartDraft.OutOfQuota @out)
    {
        if (@out.Instead is not { } instead) return;
        var others = Json.Of([.. (Draft?.Swap ?? Json.Null).Object.Where(s => s.Key != @out.Agent).Select(s => (s.Key, s.Value))]);
        swap = Swapped(@out) ? others : others.With(@out.Agent, instead);
        Picked();
    }

    private void Afresh() => (picked, controls, swap) = (null, Json.Of(), null);

    private Json Body()
    {
        var body = Json.Of();
        if (Who is { } who) body = body.With("who", who.Json);
        if (Project is { } project) body = body.With("project", project.Id);
        if (Who is Who.Single && controls.Object.Count > 0) body = body.With("controls", controls);
        if (swap is not null) body = body.With("swap", swap);
        return body;
    }

    /// <summary>Ask the server about what is picked now; an answer about something else than that is not taken.</summary>
    internal async Task ReadDraft()
    {
        var body = Body();
        try
        {
            var said = await root.Api.Post("/api/start/draft", body);
            if (body != Body()) return;
            drafted = body;
            Draft = new(said);
        }
        catch (ApiException)
        {
            // Starting says what is wrong.
        }
    }

    /// <summary>Why it cannot start as it stands; null when it can.</summary>
    public string? Hindrance => Who is not { } who ? L.Text("还没有人") : root.CrewOf(who) is { Lead: null } crew ? root.LeadProblem(crew) : Draft?.Problems is [var problem, ..] ? problem.Text : (string.IsNullOrWhiteSpace(Text) && Images.Count == 0 ? L.Text("先写下想做的事") : null);

    /// <summary>Start it, and show it.</summary>
    public async Task Start()
    {
        if (Starting || Hindrance is not null) return;
        Starting = true;
        try
        {
            // Sent right after a pick: what the server said was of someone or somewhere else. Who would stand in now was not on the page, so nobody does unasked: out of quota,
            // it stops and asks.
            var read = drafted == Body();
            if (drafted != Body()) await ReadDraft();
            if (Hindrance is not null) return;
            var body = Body().With("text", Text);
            if (Images.Count > 0) body = body.With("images", Json.List(Images.Select(i => i.Json)));
            if (Draft is { } said && drafted == Body())
            {
                if (said.Uncommitted is { CanCarry: true }) body = body.With("carry", Carry);
                // Only what the page says: an Agent that has its quota again is not left.
                if (read && !said.Swap.IsNull) body = body.With("swap", Json.Of([.. said.Swap.Object.Where(s => said.Quota.Any(q => q.Agent == s.Key)).Select(s => (s.Key, s.Value))]));
            }
            if (await Send(body) is null) return;
            if (recruiting?.Place == place) recruiting = null;
            (Text, Images) = ("", []);
            Carry = true;
            Afresh();
        }
        finally
        {
            Starting = false;
        }
    }

    private static string NotStarted => L.Text("没有开始");

    /// <summary>The id of what it started, shown now; null when it did not start.</summary>
    private async Task<string?> Send(Json body)
    {
        try
        {
            var started = await root.Api.Post("/api/start", body, body["images"].IsNull ? null : TimeSpan.FromMinutes(2));
            root.Done(NotStarted);
            _ = root.LoadSidebar();
            root.Open(new Screen.Record(started["id"].Str, Owners.Of(started["owner"].Str)));
            return started["id"].Str;
        }
        catch (ApiException e)
        {
            root.Fail(e, NotStarted);
            return null;
        }
    }

    // MARK: Started from other pages

    public Task Chat(One one)
    {
        Remember(one);
        return Send(Json.Of(("who", new Who.Single(one).Json)));
    }

    public async Task Recruit(One one)
    {
        var (wanted, from) = (Text.Trim(), (place, Project?.Id, picked));
        if (await Send(Json.Of(("who", new Who.Single(one).Json))) is not { } id) return;
        recruiting = (id, from.place, from.Id, from.picked);
        if (wanted.Length == 0) return;
        // What it is wanted for, to go on from; the person sends it.
        if (records.Shown is { } shown && shown.Id == id && shown.Lead.Draft.Length == 0) shown.Lead.Draft = L.Text($"我想做的事：{wanted}\n现有的数字员工里没有合适的，帮我看看缺什么人。");
    }

    public bool Recruits(string chat) => recruiting?.Chat == chat;

    public void Join(IReadOnlyList<string> ids)
    {
        if (recruiting is not var (_, at, project, who)) return;
        recruiting = null;
        root.Open(new Screen.Start(at));
        Enter(at);
        if (at == StartPlace.Anywhere) PickProject(project);
        picked = who;
        var made = ids.Select(id => new One(One.Kind.Employee, id)).ToList();
        if (Project is null)
        {
            if (made.Count > 0) PickWho(new Who.Single(made[0]));
            return;
        }
        Team.Take(Crew with { Seats = [.. Crew.Seats, .. made.Where(m => !Crew.Has(m)).Select(m => new Seat(m))] });
    }

    /// <summary>The page was set to someone from elsewhere: the caret goes to its box, on the page already shown too.</summary>
    public event Action? Prepared;

    public void Prepare(Who who, string? project)
    {
        var to = project is null ? StartPlace.Anywhere : new StartPlace(project);
        root.Open(new Screen.Start(to));
        Enter(to);
        // A team works in a project: the temporary chat picked there last is not for it.
        if (who is not Who.Single) loose = false;
        PickWho(who);
        Prepared?.Invoke();
    }
}

/// <summary>The team of the start page as it is put together there. It is who the page's store has picked, and holds nothing of its own.</summary>
public sealed class StartCrew(AppStore root, StartStore start) : CrewDraft(root, Crew.Empty)
{
    public override Crew Crew { get => start.Crew; protected set => start.PickCrew(value); }

    /// <summary>The draft says why who leads it can't.</summary>
    public override string? LeadNote => Crew.Lead is null ? base.LeadNote : null;

    /// <summary>Who is picked changed, here or elsewhere.</summary>
    internal void Moved() => Tell(nameof(Crew));
}
