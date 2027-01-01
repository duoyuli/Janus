using Janus.Base;
using Janus.Wire;

namespace Janus.State;

/// <summary>A task or a chat that is open: what the server works out of it, read again as its stream says it moved on, and what the person does in it.</summary>
public sealed partial class RecordModel : Observable, IRecord, IDoors
{
    private readonly AppStore root;
    private readonly CancellationTokenSource closed = new();
    /// <summary>The members it was started with.</summary>
    private Json members = Json.Null;
    /// <summary>Who it was given to: the team its start makes, while nobody is on it yet.</summary>
    private Who? given;
    /// <summary>Its newest event: where its stream goes on.</summary>
    private int last;
    private CancellationTokenSource round = new();
    private TaskCompletionSource read = new();
    private bool waiting;
    private bool due;
    private Task? pump;
    private DateTime asked;
    /// <summary>The conversations looked at so far, each with its draft and what was opened in it.</summary>
    private readonly Dictionary<SessionTarget, Conversation> talks = [];
    /// <summary>The latest preview of each session, by its key: a conversation opened while its agent writes starts with it.</summary>
    private readonly Dictionary<string, (int Seq, LivePreview? Preview)> previews = [];

    /// <summary>Events closer together than this are read as one.</summary>
    internal TimeSpan Burst { get; init; } = TimeSpan.FromMilliseconds(60);
    /// <summary>The least time from one read of a busy record to the next.</summary>
    internal TimeSpan Spacing { get; init; } = TimeSpan.FromMilliseconds(300);
    /// <summary>How long it waits after a read that did not come back; twice as long after each next one, up to <see cref="Longest"/>.</summary>
    internal TimeSpan Backoff { get; init; } = TimeSpan.FromSeconds(2);
    private static readonly TimeSpan Longest = TimeSpan.FromSeconds(30);

    /// <param name="within">It is shown in the panel of the chat that handed it out.</param>
    public RecordModel(AppStore root, string id, Owner owner, bool within = false)
    {
        Panel = new(within ? new PanelTab.Talk() : null);
        (this.root, Id, Owner, Path) = (root, id, owner, owner.Path(id));
        Lead = Talk(SessionTarget.Lead);
        Asks = new(this, KeepWritten);
        Delivery = new(Asks);
        Reviews = new(this);
        Audit = new(this);
        Panel.Changed += what =>
        {
            if (what != nameof(SidePanel.Open)) return;
            ShowBeside(Panel.Open?.Session);
            ShowWork(Panel.Open as PanelTab.Work);
            ShowSubagent(Panel.Open as PanelTab.Subagent);
            if (Counts && Loaded) News();
        };
    }

    public AppStore Root => root;
    public string Id { get; }
    public Owner Owner { get; }
    public string Path { get; }
    public string Folder => View.Workdir;

    /// <summary>What the person does with its requests.</summary>
    public Asks Asks { get; }

    /// <summary>The latest delivery, to look over.</summary>
    public DeliveryReview Delivery { get; }

    /// <summary>What it changed, to review.</summary>
    public Reviews Reviews { get; }

    /// <summary>Open the panel at the changes: the whole task's, or <paramref name="of"/>'s when one piece's are asked for.</summary>
    public void ShowChanges(Output? of = null)
    {
        Reviews.Ask(of);
        Panel.Show(new PanelTab.Changes());
    }

    /// <summary>Everything that was recorded of it.</summary>
    public AuditLog Audit { get; }

    /// <summary>Its newest event.</summary>
    public int Last => last;
    internal CancellationToken Closed => closed.Token;

    /// <summary>Open the panel at the audit log: at the event <paramref name="at"/>, or at everything about <paramref name="subtask"/>.</summary>
    public void ShowAudit(int? at = null, string subtask = "")
    {
        Audit.Turn(at, subtask);
        Panel.Show(new PanelTab.Audit());
    }

    /// <summary>The conversation in the middle of the page.</summary>
    public Conversation Lead { get; }

    /// <summary>What shows beside it.</summary>
    public SidePanel Panel { get; }

    /// <summary>The one beside it, a member's or a subtask's; null while there is none.</summary>
    public Conversation? Beside { get; private set => Set(ref field, value); }

    /// <summary>The conversations on the page: only these are read.</summary>
    public IEnumerable<Conversation> Shown => Beside is { } beside ? [Lead, beside] : [Lead];

    /// <summary>The conversation with <paramref name="target"/>: always the same one, so what was written in it is there when it is opened again.</summary>
    public Conversation Talk(SessionTarget target)
    {
        if (talks.TryGetValue(target, out var had)) return had;
        var talk = talks[target] = new(target);
        talk.Changed += property => { if (property == nameof(Conversation.Draft)) Suggest(talk); };
        if (previews.TryGetValue(target.Key, out var live)) talk.Take(live.Seq, live.Preview);
        return talk;
    }

    /// <summary>Put the conversation with <paramref name="target"/> beside the lead's and read it at once; null closes the one that is there. The
    /// lead's stays in the middle and is never beside itself.</summary>
    internal void ShowBeside(SessionTarget? target)
    {
        var talk = target is null || target == SessionTarget.Lead ? null : Talk(target);
        if (talk == Beside) return;
        Beside = talk;
        if (talk is not null && !closed.IsCancellationRequested) _ = Open(talk);
    }

    private async Task Open(Conversation talk)
    {
        try { await Load(talk, closed.Token); }
        catch (OperationCanceledException) { /* Closed. */ }
        catch (ApiException) { News(); }
    }

    public RecordView View { get; private set => Set(ref field, value); } = RecordView.Empty;

    /// <summary>The project it works in, by the name it had then where that one is gone; null for a loose chat.</summary>
    public (string Id, string Name)? Project { get; private set => Set(ref field, value); }

    /// <summary>The project of <paramref name="record"/> (`GET {Path}`).</summary>
    public static (string Id, string Name)? ProjectOf(Json record, AppStore root)
    {
        var project = record["run"]["snapshot"]["project"];
        return project["id"].Str is { Length: > 0 } of ? (of, root.Project(of)?.Name ?? project["name"].Str) : null;
    }

    /// <summary>It was read at least once.</summary>
    public bool Loaded { get; private set => Set(ref field, value); }

    /// <summary>Why it could not be opened; null once it was.</summary>
    public Problem? Failure { get; private set => Set(ref field, value); }

    /// <summary>The service says there is no such record.</summary>
    public bool Gone { get; private set => Set(ref field, value); }

    /// <summary>The service holds it, and its session goes on. One it does not hold takes a message all the same, which brings it back.</summary>
    public bool Live { get; private set => Set(ref field, value); }

    /// <summary>The person scrolls. A read of a busy record lays the conversation out again, which under the pointer is a stutter: it waits until
    /// they stop.</summary>
    public bool Scrolling
    {
        get;
        set
        {
            field = value;
            if (!value && due) News();
        }
    }

    /// <summary>Read it, and follow it until it is closed.</summary>
    internal async Task Follow()
    {
        var failures = 0;
        while (!closed.IsCancellationRequested)
        {
            round = CancellationTokenSource.CreateLinkedTokenSource(closed.Token);
            var stop = round.Token;
            var again = false;
            try
            {
                var record = await root.Api.Get($"{Reads}?events=0", stop: stop);
                var others = members;
                members = record["run"]["snapshot"]["members"];
                given = Wire.Who.Of(record["run"]["snapshot"]["who"]);
                Project = ProjectOf(record, root);
                last = record["seq"].Int ?? 0;
                Audit.CatchUp();
                previews.Clear();
                foreach (var talk in talks.Values) talk.Forget();
                await LoadView(stop);
                ReadSubagentOn();
                // The view may have had them before it was known who they are, and be the same still.
                if (!members.Equals(others)) Tell(nameof(View));
                Lives(record["live"].Truthy);
                (Failure, Loaded, Gone, failures) = (null, true, false, 0);
                read.TrySetResult();
                again = await Hear(stop);
            }
            catch (Exception e) when (e is ApiException or HttpRequestException or IOException or OperationCanceledException)
            {
                if (closed.IsCancellationRequested) break;
                // Asked to read it again from the start (`Reread`).
                if (stop.IsCancellationRequested) continue;
                if (!Loaded && e is not OperationCanceledException) Failure = Problem.Of(e) with { Context = L.Text("打不开这个任务") };
                read.TrySetResult();
                Gone = e is ApiException { Status: 404 };
            }
            if (again) continue;
            // The service restarts, or is gone for a moment.
            var wait = TimeSpan.FromTicks(Math.Min(Longest.Ticks, Backoff.Ticks << Math.Min(failures++, 8)));
            waiting = true;
            try { await Task.Delay(wait, stop); }
            catch (OperationCanceledException) { /* Asked for sooner, or closed. */ }
            waiting = false;
        }
        read.TrySetResult();
    }

    /// <summary>Follow the record's stream until it ends; whether something was missed, so it has to be read again at once.</summary>
    private async Task<bool> Hear(CancellationToken stop)
    {
        // A subagent's page has none: the record it works in says when it did more (`ReadSubagentOn`).
        if (child is not null) await Task.Delay(Timeout.Infinite, stop);
        await foreach (var item in root.Api.Record(Path, last, stop))
        {
            if (item.Lagged) return true;
            if (item.Name == "live")
            {
                var seq = item.Content["seq"].Int ?? 0;
                foreach (var (key, content) in item.Content["previews"].Object)
                {
                    var preview = LivePreview.Of(content);
                    previews[key] = (seq, preview);
                    talks.Values.FirstOrDefault(t => t.Target.Key == key)?.Take(seq, preview);
                }
                ReadSubagentOn();
                // The view reads otherwise now, with no event of its own.
                if (item.Content["view"].Bool is true && Replay is null) News();
            }
            else if (item.Name.Length == 0)
            {
                var seq = item.Content["seq"].Int ?? 0;
                if (seq <= last) continue;
                if (seq != last + 1) return true;
                last = seq;
                Audit.Hear(new(item.Content));
                // Its project and who is on it are the record's own, which the view does not say.
                if (item.Content["type"].Str is "run.in_project" or "run.crew" or "run.crew_changed") return true;
                // The session offers other commands now.
                if (item.Content["type"].Str == "session.commands")
                    foreach (var talk in Shown.Where(t => t.Draft.StartsWith('/'))) Suggest(talk);
                // An earlier moment stays what it was.
                if (Replay is null) News();
            }
        }
        return false;
    }

    /// <summary>Read the whole of it again now; done when that was answered.</summary>
    public Task Reread()
    {
        if (closed.IsCancellationRequested) return Task.CompletedTask;
        if (read.Task.IsCompleted) read = new(TaskCreationOptions.RunContinuationsAsynchronously);
        round.Cancel();
        return read.Task;
    }

    /// <summary>The service answers again, or writes in another language now.</summary>
    internal void Refresh()
    {
        if (waiting) _ = Reread();
        else News();
        Work?.Refresh();
        Subagent?.Refresh();
    }

    /// <summary>The person has it before them. A chat's session opens then if it was closed, so its settings are there before anything is sent.</summary>
    internal void Look()
    {
        if (Loaded && View.Chat) _ = Act(Json.Of(("type", "open")));
        Work?.Look();
    }

    /// <summary>Something of it changed: its view is read a moment later, one read at a time however much comes.</summary>
    internal void News()
    {
        due = true;
        if (pump is null or { IsCompleted: true }) pump = Pump();
    }

    private async Task Pump()
    {
        while (due && !Scrolling && !closed.IsCancellationRequested)
        {
            var since = DateTime.UtcNow - asked;
            await Task.Delay(since + Burst > Spacing ? Burst : Spacing - since);
            if (Scrolling || closed.IsCancellationRequested) return;
            due = false;
            try { await LoadView(closed.Token); }
            catch (OperationCanceledException) { return; }
            catch (ApiException)
            {
                // The page keeps what it shows and asks again.
                due = true;
                await Task.Delay(Backoff);
            }
        }
    }

    private async Task LoadView(CancellationToken stop)
    {
        asked = DateTime.UtcNow;
        await Task.WhenAll([.. Shown.Select(talk => Load(talk, stop)), .. Counts ? [Count()] : Array.Empty<Task>()]);

        async Task Count()
        {
            var at = Replay;
            var used = Usage.Of(await root.Api.Get($"{Path}/usage?until={at ?? last}", stop: stop));
            if (at == Replay) Usage = used;
        }
    }

    /// <summary>Read the record with the rows of <paramref name="talk"/>. What it says of the record as a whole is taken from the lead's.</summary>
    private async Task Load(Conversation talk, CancellationToken stop)
    {
        var (opened, from, at) = (string.Join(',', talk.Opened), talk.From, Replay);
        var view = new RecordView(await root.Api.Get($"{Reads}/view?session={Api.Q(talk.Target.Key)}&events=1{(root.WholeProcess ? "&detail=1" : "")}{(opened.Length > 0 ? $"&open={opened}" : "")}{(from.Count > 0 ? $"&from={string.Join(',', from)}" : "")}{(at is null ? "" : $"&until={at}")}", stop: stop));
        // The person went to another moment meanwhile, which is read next.
        if (at != Replay) return;
        // They went further up meanwhile: it may be without the rows they read.
        if (talk.From is { Count: > 0 } now && !now.Equals(from))
        {
            News();
            return;
        }
        if (talk != Lead)
        {
            talk.Take(view, at);
            return;
        }
        // Two reads that overlapped: what is newer stays.
        if (at == drawn && view.Seq < View.Seq) return;
        drawn = at;
        if (at is null)
        {
            // Before the view, whose page draws them.
            OutOfQuota = Waits(view);
            Asks.Show(view.Cards, view.Seq);
            Audit.Rules = AuditRules.Of(view.Json);
        }
        View = view;
        FollowWork(view.Dispatched);
        Delivery.Show(Wire.Delivery.Of(view.Json));
        Reviews.Show(new(view.Json));
        Lead.Take(view, at);
        if (!Loaded || at is not null) return;
        // The service took it up again (it left the queue, its session opened), or let it go.
        if (view.Live && !lives) _ = Reread();
        else Lives(view.Live);
    }

    /// <summary>The person opened row <paramref name="id"/> of <paramref name="on"/> or folded it. What an opened one shows comes with the next view.</summary>
    public void Set(Conversation on, int id, bool open)
    {
        on.Set(id, open);
        if (open) News();
    }

    /// <summary>The person asked for more of a long turn's work, <paramref name="row"/>.</summary>
    public void Older(Conversation on, Row.Older row)
    {
        on.Reach(row);
        News();
    }

    /// <summary>The person reads further up in <paramref name="talk"/>. A view that is on its way was asked for before that: once more, for what is held open.</summary>
    public void Hold(Conversation talk)
    {
        var open = talk.Opened.Count();
        talk.Hold();
        if (talk.Opened.Count() > open) News();
    }

    /// <summary>What the person was writing on <paramref name="card"/>, which waits no more, goes into the field they write in now, after what is there.</summary>
    private void KeepWritten(AskCard card, string words)
    {
        // The panel's when it was asked there: that is where they wrote.
        var talk = Shown.LastOrDefault(t => t.WasAsked(card.Key)) ?? Lead;
        talk.Draft = talk.Draft.Length == 0 ? words : $"{talk.Draft}\n{words}";
        root.Show(L.Text("这个请求不用回答了，你写的已移到输入框"));
    }

    // MARK: What the person does

    /// <summary>Do <paramref name="body"/>: once, however often it is sent (`commandId`), and judged by the service on what the record is when it arrives. Which event the page had got
    /// to goes unsaid: an agent at work writes them all the time. A 409 may have met the record between two states (a task just off the queue), so it is read again and the action sent
    /// once more. Going to another page or record does not call it off. Whether it was done; if not, why is said.</summary>
    public async Task<bool> Act(Json body)
    {
        if (Replay is not null) return false;
        body = body.With("commandId", Guid.NewGuid().ToString());
        for (var attempt = 0; ; attempt++)
        {
            try
            {
                var answer = await root.Api.Post($"{Path}/actions", body);
                // Settled elsewhere meanwhile: the server says so, and the page still shows it as it was.
                if (answer["note"].String is { } note)
                {
                    root.Show(note);
                    News();
                    return false;
                }
                // It goes on from here: follow it.
                if (!Live) await Reread();
                return true;
            }
            catch (ApiException e) when (e.Status == 409 && attempt == 0)
            {
                await Reread();
            }
            catch (ApiException e)
            {
                root.Fail(e);
                return false;
            }
        }
    }

    public Task<bool> Do(Conversation on, Mode.Act act) => Act(act == Mode.Act.ResumeRun ? Json.Of(("type", "resumeRun")) : on.Target.Action(act switch
    {
        Mode.Act.Interrupt => "interrupt",
        Mode.Act.TakeOver => "takeOver",
        Mode.Act.HandBack => "handBack",
        Mode.Act.Finish => "finish",
        _ => throw new ArgumentOutOfRangeException(nameof(act), act, "a message has words (`Send`)"),
    }));

    public Task<bool> Pick(Conversation on, Control control, string value) =>
        Act(on.Target.Action("control").With("id", control.Id).With("value", value).With("via", control.Via));

    /// <summary>Stop one of the commands the agent of <paramref name="on"/> runs in the background.</summary>
    public Task<bool> StopBackground(Conversation on, string id) => Act(on.Target.Action("stopBackground").With("id", id));

    /// <summary>The approval over <paramref name="on"/>'s composer, answered from the keyboard while nothing is written there and no picture waits to go. Whether there was one to answer.</summary>
    public bool AnswerDocked(Conversation on, bool deny) => MayAnswer(on, deny) && Asks.AnswerDocked(on.Waiting[on.Showing].Card, deny);

    public bool MayAnswer(Conversation on, bool deny) =>
        on.Draft.Length == 0 && on.Images.Count == 0 && on.Waiting.Count > 0 && on.Waiting[on.Showing].Card is var card && (Live || card.Of is not null) && Asks.Docked(card, deny) is not null;

    /// <summary>The same with what they do and how they run. The one of a chat or a Loop leads nobody.</summary>
    public Speaker Speaker(string member)
    {
        var (at, line) = (members.Array.FirstOrDefault(m => m["id"].Str == member) ?? Json.Null, View.Team.Line(member));
        return new(Who(member), at["lead"].Truthy && Owner == Owner.Run, at["duty"].Str, line?.Setup ?? "", line?.Version ?? "");
    }

    Speaker IRecord.Who(string member) => Speaker(member);

    /// <summary>Who <paramref name="target"/>'s conversation is with: a subtask's, the one it was given to.</summary>
    public Speaker With(SessionTarget target) => Speaker(target.What == SessionTarget.Kind.Member ? target.Id : View.Team.Subtask(target.Id)?.Member ?? target.Id);

    Action<int>? IRecord.Audited => Owner == Owner.Run ? seq => ShowAudit(seq) : null;

    /// <summary>The lead's is in the middle already; the others open in the panel.</summary>
    void IRecord.OpenSession(SessionTarget session)
    {
        if (session == SessionTarget.Lead)
        {
            Panel.Uncover();
            Lead.Write();
        }
        else Panel.Show(session.What == SessionTarget.Kind.Subtask ? new PanelTab.Subtask(session.Id) : new PanelTab.Member(session.Id));
    }

    /// <summary>Bring row <paramref name="id"/> of the conversation with the lead into view, out from under the panel.</summary>
    public void Reveal(int id)
    {
        Panel.Uncover();
        Lead.Show(id);
    }

    /// <summary>Bring the turn that went on at <paramref name="at"/> (ms) into view.</summary>
    public void RevealTurn(double at)
    {
        if (Lead.TurnAt(at) is { } turn) Reveal(turn);
    }

    /// <summary>Bring the next thing that waits on the person into view, one at each call.</summary>
    public void NextMention()
    {
        var waiting = View.Mentions.ToList();
        if (waiting.Count > 0) Reveal(waiting[(waiting.IndexOf(Lead.Jump?.Row ?? -1) + 1) % waiting.Count]);
    }

    /// <summary>What it used; null until the plan, which shows it, was opened.</summary>
    public Usage? Usage { get; private set => Set(ref field, value); }

    private bool Counts => Panel.Open is PanelTab.Plan;

    /// <summary>Its time goes on.</summary>
    public bool Ticks => Live && View.Team is { AtWork: true, Start: > 0 };

    /// <summary>What it used, in a line and in full, at <paramref name="now"/> (ms).</summary>
    public (string Line, string Voice) Used(double now) => Usage?.Total(View.Team.Progress, now, Ticks ? View.Team.Start : null) ?? ("", "");

    /// <summary>Those on it, as it was last put together.</summary>
    public IEnumerable<Member> Members => members.Array.Select(Member.Of);

    /// <summary>Who <paramref name="member"/> is: someone in it, the person, or Janus.</summary>
    public Person Who(string member)
    {
        if (member == "user") return new(member, L.Text("你"), Hue.Grey, false, null);
        if (members.Array.FirstOrDefault(m => m["id"].Str == member) is not { } m) return new(member, member == "janus" ? "Janus" : member, Hue.Grey, false, null);
        var employee = m["employee"].Str;
        return employee.Length > 0 ? new(employee, m["name"].Str, View.Hue(member), true, null) : new(m["agent"].Str, m["name"].Str, Hue.Grey, false, m["kind"].String);
    }

    internal void Close()
    {
        closed.Cancel();
        Work?.Close();
        Subagent?.Close();
    }
}
