using System.Collections.Immutable;
using Janus.Base;
using Janus.Platform;
using Janus.Wire;

namespace Janus.State;

/// <summary>Where the steward reads: adding, changing and removing sources, and tidying the folders the person lets it tidy.</summary>
public sealed partial class StewardStore
{
    /// <summary>Collecting and tidying take a while; the request waits for them.</summary>
    private static readonly TimeSpan Collecting = TimeSpan.FromSeconds(120);

    /// <summary>The longest a change to one file waits for the program that has it open (`sys::once_free`), and a little more.</summary>
    private static readonly TimeSpan InUse = TimeSpan.FromSeconds(6);

    /// <summary>The sources opened to what they read and brought in, by id.</summary>
    public ImmutableHashSet<string> Unfolded { get; private set => Set(ref field, value); } = [];

    /// <summary>The accounts whose skipped things show, by source.</summary>
    public ImmutableHashSet<string> Aside { get; private set => Set(ref field, value); } = [];

    /// <summary>The folders of records just added, marked for a moment, by path.</summary>
    public ImmutableHashSet<string> Fresh { get; private set => Set(ref field, value); } = [];

    /// <summary>The plans opened to their changes, by id.</summary>
    public ImmutableHashSet<string> Planned { get; private set => Set(ref field, value); } = [];

    /// <summary>The changes the person took out of a plan, by the plan's id.</summary>
    public ImmutableDictionary<string, ImmutableHashSet<int>> LeftOut { get; private set => Set(ref field, value); } = ImmutableDictionary<string, ImmutableHashSet<int>>.Empty;

    /// <summary>The account being connected; null while its sheet is not open.</summary>
    public StewardConnect? Connecting => (Root.Sheet as ConnectSheet)?.Connect;

    public void Unfold(string source, bool open) => Unfolded = open ? Unfolded.Add(source) : Unfolded.Remove(source);
    public void ShowAside(string source, bool open) => Aside = open ? Aside.Add(source) : Aside.Remove(source);
    public void ShowPlan(string plan, bool open) => Planned = open ? Planned.Add(plan) : Planned.Remove(plan);

    // MARK: Sources

    /// <summary>Read every source now.</summary>
    public async Task Collect()
    {
        if (await Change(api => api.Post("/api/steward/collect", Json.Of(), Collecting), L.Text("收集失败")) is { } answer) Root.Show(answer["note"].Str);
    }

    /// <summary>Add one of what can be added: a folder is picked first, an account connected through its sheet, another folder of records goes on the source there is.</summary>
    public async Task Add(StewardAddable item)
    {
        switch (item.Kind)
        {
            case SourceKind.Connector:
                if (View?.Presets.FirstOrDefault(p => p.Id == item.Preset) is { } preset) new StewardConnect(this, preset).Show();
                break;
            case SourceKind.Folder:
                if (await Root.Services.Effects.PickFolder() is { } folder) await Create(("kind", "folder"), ("path", folder));
                break;
            case SourceKind.Sessions when item.Source is { } there:
                if (View?.Sources.FirstOrDefault(s => s.Id == there) is { } source) await AddRecords(source);
                break;
            case SourceKind.Sessions: await Create(("kind", "sessions")); break;
        }
    }

    private Task Create(params (string, Json)[] source) => Change(api => api.Post("/api/steward/sources", Json.Of(source)), L.Text("没加上"));

    /// <summary>Change some of what is set of a source; whether the server took it.</summary>
    public async Task<bool> ChangeSource(string id, params (string, Json)[] to) => await Change(api => api.Put($"/api/steward/sources/{Api.Q(id)}", Json.Of(to)), L.Text("没改成")) is not null;

    /// <summary>Let the person pick another folder of records for <paramref name="source"/>. Whose it is and where in it the records are is the server's to say; what it made of it is marked a moment.</summary>
    public async Task AddRecords(StewardSource source)
    {
        if (await Root.Services.Effects.PickFolder() is not { } folder) return;
        if (!await ChangeSource(source.Id, ("records", Json.List(source.Folders.Select(f => f.Json).Append(Json.Of(("path", folder))))))) return;
        Unfold(source.Id, true);
        var added = Fresh = [.. (View?.Sources.FirstOrDefault(s => s.Id == source.Id)?.Folders ?? []).Select(f => f.Path).Except(source.Folders.Select(f => f.Path))];
        await Task.Delay(2400);
        if (Fresh == added) Fresh = [];
    }

    public Task<bool> DropRecords(StewardSource source, StewardSource.Records folder) => ChangeSource(source.Id, ("records", Json.List(source.Folders.Where(f => f != folder).Select(f => f.Json))));

    /// <summary>Read some of Janus's own conversations, or no longer.</summary>
    public Task<bool> ReadOwn(StewardSource source, StewardSource.Own own, bool on) =>
        ChangeSource(source.Id, ("janus", Json.List(source.Janus.Where(o => o == own ? on : o.On).Select(o => o.Of))));

    /// <summary>Remove a source with what came in from it, once the person said so.</summary>
    public async Task Remove(StewardSource source)
    {
        var text = source.Account is { } account ? $"{L.Text("从它收进来的内容和它的登录一起删掉。")} {account.Revoke}" : L.Text("从它收进来的内容一起删掉，原来的文件不受影响。");
        if (await Root.Services.Effects.Ask(new(L.Text($"移除「{source.Name}」？"), text, L.Text("移除")))) await Change(api => api.Delete($"/api/steward/sources/{Api.Q(source.Id)}"), L.Text("没移除"));
    }

    // MARK: Accounts

    /// <summary>Open the sheet of a connected account again, at the step that signs it in or at <paramref name="at"/>. The other side may take a while to answer; a sheet the person opened meanwhile stays, with what they typed in it, and the connection is given up.</summary>
    public async Task ConnectAgain(StewardSource source, ConnectStep at)
    {
        if (View?.Presets.FirstOrDefault(p => p.Id == source.Account?.Preset) is not { } preset) return;
        try
        {
            var flow = await Root.Api.Post("/api/steward/connect", Json.Of(("source", source.Id)), StewardConnect.Reaching);
            if (Root.Sheet is null)
            {
                new StewardConnect(this, preset, new(flow), at).Show();
                return;
            }
            Root.Show(L.Text($"另一个窗口开着，没有打开「{source.Name}」。关掉后再点一次"));
            await StewardConnect.Drop(Root.Api, flow["flow"].Str);
        }
        catch (ApiException e) { Root.Fail(e, L.Text("没打开")); }
    }

    /// <summary>Sign an account out, once the person said so; what it collected stays.</summary>
    public async Task SignOut(StewardSource source)
    {
        if (await Root.Services.Effects.Ask(new(L.Text($"退出「{source.Name}」的登录？"), $"{L.Text("收进来的内容留着，重新登录后接着收。")} {source.Account?.Revoke}", L.Text("退出登录"))))
            await Change(api => api.Post($"/api/steward/sources/{Api.Q(source.Id)}/sign-out", Json.Of()), L.Text("没退出"));
    }

    /// <summary>What the person wrote of what they want of an account and did not save, by source, each with what was saved as they began.</summary>
    private readonly Dictionary<string, (string From, string Text)> wants = [];
    /// <summary>What is being saved of it, by source, from when it goes until what is saved is read again.</summary>
    private readonly Dictionary<string, string> saving = [];

    /// <summary>What they want of <paramref name="source"/> as the box has it: what they wrote, else what is <paramref name="saved"/>. What was added to the saved one since (「以后收这类」) goes on
    /// what they wrote too, which would take it out again as it is saved.</summary>
    public string Want(string source, string saved)
    {
        var goes = saving.TryGetValue(source, out var sent);
        if (!wants.TryGetValue(source, out var mine)) return goes ? sent! : saved;
        if (!goes && mine.From != saved && saved.StartsWith(mine.From.TrimEnd(), StringComparison.Ordinal))
            wants[source] = mine = (saved, mine.Text == saved ? saved : mine.Text.TrimEnd() + saved[mine.From.TrimEnd().Length..]);
        return mine.Text;
    }

    public void WriteWant(string source, string saved, string text)
    {
        // Written while the last is being saved: that one is what this changes.
        if (saving.TryGetValue(source, out var sent)) saved = sent;
        if (text == saved) wants.Remove(source);
        else wants[source] = (saved, text);
    }

    /// <summary>Save what they wrote. Not taken, it is there to save again, as is what they wrote meanwhile.</summary>
    public async Task SaveWant(string source)
    {
        if (saving.ContainsKey(source) || !wants.Remove(source, out var mine)) return;
        saving[source] = mine.Text;
        var taken = false;
        try { taken = await ChangeSource(source, ("want", mine.Text)); }
        finally
        {
            saving.Remove(source);
            if (!taken) WriteWant(source, mine.From, wants.TryGetValue(source, out var since) ? since.Text : mine.Text);
        }
    }

    /// <summary>Collect what is like a skipped thing from now on.</summary>
    public async Task CollectLike(string source, StewardAccount.Left left)
    {
        if (await Change(api => api.Post($"/api/steward/sources/{Api.Q(source)}/collect-kind", Json.Of(("key", left.Key))), L.Text("没改成")) is { } answer) Root.Show(answer["line"].Str);
    }

    // MARK: Tidying

    /// <summary>Have it look at a folder now, and propose a plan.</summary>
    public Task Tidy(string source) => Change(api => api.Post($"/api/steward/sources/{Api.Q(source)}/tidy", Json.Of()), L.Text("没开始收拾"));

    /// <summary>Take the person to a plan, opened.</summary>
    public void Look(TidyPlan plan)
    {
        ShowPlan(plan.Id, true);
        Tab = StewardTab.Today;
    }

    public ImmutableHashSet<int> Without(string plan) => LeftOut.GetValueOrDefault(plan) ?? [];

    /// <summary>Have a plan do <paramref name="changes"/>, or leave them out.</summary>
    public void Keep(string plan, IEnumerable<int> changes, bool on) => LeftOut = LeftOut.SetItem(plan, on ? Without(plan).Except(changes) : Without(plan).Union(changes));

    /// <summary>Do a plan but for what was taken out of it; what was done is said, and what could not be.</summary>
    public async Task Run(TidyPlan plan)
    {
        // The service waits some seconds for each file another program has open, one after another.
        var most = Collecting + plan.Groups.Sum(g => g.Changes.Count) * InUse;
        var skip = Json.List(Without(plan.Id).Order().Select(i => (Json)i));
        if (await Change(api => api.Post($"/api/steward/tidy-plans/{Api.Q(plan.Id)}/run", Json.Of(("skip", skip)), most), L.Text("没收拾成")) is not { } answer) return;
        Gone(plan);
        var skipped = string.Join(L.Text("；"), answer["skipped"].Strings);
        Root.Show(skipped.Length == 0 ? answer["line"].Str : L.Text($"{answer["line"].Str}：{skipped}"));
    }

    /// <summary>Set a plan aside; nothing is done.</summary>
    public async Task Dismiss(TidyPlan plan)
    {
        if (await Change(api => api.Post($"/api/steward/tidy-plans/{Api.Q(plan.Id)}/dismiss", Json.Of()), L.Text("没存上")) is not null) Gone(plan);
    }

    private void Gone(TidyPlan plan) => (Planned, LeftOut) = (Planned.Remove(plan.Id), LeftOut.Remove(plan.Id));
}
