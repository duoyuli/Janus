using Janus.Base;
using Janus.Wire;

namespace Janus.State;

/// <summary>What the panel beside the conversation with the steward shows, in the order of its tabs.</summary>
public enum StewardTab { Today, FollowUps, Briefs, Wiki, Sources, Activity }

/// <summary>How trying the model went.</summary>
public sealed record StewardTried(bool Ok, string Text);

/// <summary>
/// The steward: everything its page and its settings show comes in one view the server writes, read when one of them first shows and again when the global stream says the steward changed.
/// Every action is one request, after which the view is read again at once.
/// </summary>
public sealed partial class StewardStore(AppStore root) : Observable, IStreamListener, IDoors
{
    /// <summary>The steward may be at one answer for five minutes; the request waits for it.</summary>
    private static readonly TimeSpan Answer = TimeSpan.FromSeconds(330);

    public AppStore Root { get; } = root;

    public Loadable<StewardView> Read { get; private set => Set(ref field, value); } = new Loadable<StewardView>.Idle();
    public StewardView? View => Read.Value;

    /// <summary>The page of its wiki that is open, and what is done to pages.</summary>
    public WikiStore Wiki => field ??= new(this);

    /// <summary>What it is called; 管家 until that is read.</summary>
    public string Name => View?.Name ?? L.Text("管家");

    /// <summary>What the panel shows; null while it is closed.</summary>
    public StewardTab? Tab
    {
        get;
        set
        {
            placed = true;
            if (!Set(ref field, value)) return;
            LeaveFollowUps();
            if (value is null) Full = false;
        }
    } = StewardTab.Today;

    /// <summary>The panel is where it was put: the page was laid out once, or a tab was opened or closed.</summary>
    private bool placed;

    /// <summary>The page is laid out. Where the panel would cover the conversation it starts without it, unless a tab was opened before: the first one
    /// included, which it starts on.</summary>
    public void Place(bool narrow)
    {
        if (!placed && narrow) Tab = null;
        placed = true;
    }

    /// <summary>The panel has the whole page.</summary>
    public bool Full { get; set => Set(ref field, value); }

    /// <summary>What the person has written to it and not sent.</summary>
    public string Draft { get; set => Set(ref field, value); } = "";
    public Many<Attachment> Images { get; set => Set(ref field, value); } = [];
    public bool Empty => string.IsNullOrWhiteSpace(Draft) && Images.Count == 0;

    /// <summary>Counts what was put into the box for the person to finish: the box takes the keyboard.</summary>
    public int Written { get; private set => Set(ref field, value); }

    /// <summary>When the try of the model that runs now began.</summary>
    public DateTime? Trying { get; private set => Set(ref field, value); }
    public StewardTried? Tried { get; private set => Set(ref field, value); }

    // MARK: Reading

    public Task Load() => Root.Load("steward", Brief is { } brief ? $"/api/steward?brief={Api.Q(brief)}" : "/api/steward", L.Text("读取管家失败"), () => Read, Took, j => new StewardView(j));

    /// <summary>Whether 项目主控 can take work, and the Agent of a temporary chat, come from the digital employees and the Agents.</summary>
    public Task Heard(IReadOnlyList<StreamNotice> notices) =>
        notices.Any(n => n is StreamNotice.Agent or StreamNotice.Thing(StreamNotice.Things.Steward or StreamNotice.Things.Employees)) ? ReadAll() : Task.CompletedTask;

    /// <summary>A connection under way moved on too, when the browser came back from signing in; so did what the brief that shows wrote, if it is still there.</summary>
    public Task ReadAll()
    {
        return Task.WhenAll(Read.Asked ? Again() : Task.CompletedTask, Connecting?.Reload() ?? Task.CompletedTask);
        async Task Again()
        {
            await Load();
            await ReadDrafts();
        }
    }

    // MARK: Talking

    /// <summary>Put <paramref name="text"/> into the box, for the person to make their own and send.</summary>
    public void Write(string text)
    {
        Draft = text;
        Written++;
    }

    /// <summary>Say what is written. Not taken in, it comes back to the box, unless something new is there; the answer comes into the conversation, or why there is none.</summary>
    public async Task Send()
    {
        if (Empty || View is not { Talkable: true }) return;
        var (text, images) = (Draft, Images);
        (Draft, Images, Declined) = ("", [], []);
        var body = Json.Of(("text", text.Trim()), ("images", Json.List(images.Select(i => i.Json))));
        if (await Change(api => api.Post("/api/steward/messages", body), L.Text("没发给管家")) is null && Empty) (Draft, Images) = (text, images);
    }

    /// <summary>Clear the conversation; what the steward wrote down stays.</summary>
    public async Task Clear()
    {
        if (await Root.Services.Effects.Ask(new(L.Text("清空和管家的对话？"), L.Text("对话里的消息和收到的文件都删掉，之后问它时不再带上；还没派出的草稿留着，不再附上那些文件。它已经写下的 Wiki、跟进和简报都留着。"), L.Text("清空"))) && await Change(api => api.Delete("/api/steward/messages"), L.Text("没清空")) is not null)
            Declined = [];
    }

    /// <summary>Undo one thing it did; what could not come back is said.</summary>
    public async Task Undo(string id)
    {
        if (await Change(api => api.Post($"/api/steward/activity/{Api.Q(id)}/undo", Json.Of()), L.Text("没撤销成")) is not { } answer) return;
        var left = string.Join(L.Text("；"), answer["left"].Strings);
        Root.Show(left.Length == 0 ? L.Text("已撤销") : L.Text($"已撤销，有几项没能放回：{left}"));
    }

    public void Open(HandedOff to) => Open(to.Id, to.Owner);

    public void Open(string record, Owner owner) => Root.Open(new Screen.Record(record, owner));

    /// <summary>What a line of the conversation names: only other records have a page from here.</summary>
    public void Go(Shown.Place to)
    {
        if (to is IElsewhere other) Open(other.Id, other.Owner);
    }

    public Task Stop(Dispatched work) => Root.Stop(work, work.Told ?? Name, body => Root.ActOn(work, body, Load));

    /// <summary>A picture of a message; null when it cannot be read.</summary>
    public async Task<byte[]?> Picture(string url)
    {
        try { return await Root.Api.Data(url); }
        catch (ApiException) { return null; }
    }

    // MARK: Setting it up

    /// <summary>Save some of its settings; whether the server took them.</summary>
    public async Task<bool> Save(params (string, Json)[] settings) => await Change(api => api.Put("/api/steward/settings", Json.Of(settings)), L.Text("保存失败")) is not null;

    /// <summary>Who the person is to it, but for what their accounts say.</summary>
    public async Task<bool> SaveMe(IEnumerable<string> names) =>
        await Change(api => api.Put("/api/steward/privacy", Json.Of(("me", Json.List(names.Select(n => (Json)n))))), L.Text("没存上")) is not null;

    /// <summary>Agree to what it reads and sends to the model, or withdraw that, which asks first.</summary>
    public async Task Consent(bool agree)
    {
        if (!agree && !await Root.Services.Effects.Ask(new(L.Text("撤回同意？"), L.Text("管家会停下，不再收集和唤醒；已经收进来的内容留着，要删就在这里「全部删除」。"), L.Text("撤回")))) return;
        await Change(api => api.Post("/api/steward/consent", Json.Of(("agree", agree))), L.Text("没存上"));
    }

    /// <summary>Have the model say a line; how that went shows beside the button.</summary>
    public async Task Try()
    {
        if (Trying is not null) return;
        (Trying, Tried) = (DateTime.UtcNow, null);
        try
        {
            var answer = await Root.Api.Post("/api/steward/test", Json.Of(), Answer);
            Tried = new(true, L.Text($"模型回了「{answer["reply"].Str}」· {answer["took"].Str}"));
        }
        catch (ApiException e) { Tried = new(false, L.Text($"没连上：{e.Message}")); }
        Trying = null;
        await Load();
    }

    /// <summary>Delete everything it has, once the person said so.</summary>
    public async Task Forget()
    {
        if (!await Root.Services.Effects.Ask(new(L.Text("删除管家的全部数据？"),
            L.Text("模型设置、密钥、信息源、收进来的内容、存下的会话、个人 Wiki、跟进、简报、对话和操作记录都删掉，删了就找不回来。原来的文件和同步 Wiki 的 Git 仓库不受影响。"), L.Text("全部删除")))) return;
        if (await Change(api => api.Delete("/api/steward"), L.Text("没删掉")) is null) return;
        (Tab, Full, Tried, Draft, Images, Changes, Writing) = (StewardTab.Today, false, null, "", [], Changes.Clear(), Writing.Clear());
        Declined = [];
        LeaveFollowUps();
        (Unfolded, Aside, Planned, LeftOut, Brief) = ([], [], [], LeftOut.Clear(), null);
        wants.Clear();
        (BriefPage, Drafts, draft) = (new BriefPage.Daily(), new Loadable<RoutineDrafts>.Idle(), null);
        seen.Clear();
        Wiki.Close();
        Wiki.Address = null;
    }

    private Task<Json?> Change(Func<Api, Task<Json>> ask, string failed) => Root.Mutate(ask, failed, Load);
}
