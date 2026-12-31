using Janus.Base;
using Janus.Wire;

namespace Janus.State;

/// <summary>「改「…」」: the Markdown of a page, as it was when the person began.</summary>
public sealed record WikiSheet(WikiPage Page) : Sheet("wiki-page");

/// <summary>The address of a repository to sync the wiki to, kept while the person looks at other pages: what is typed, and how its test went.</summary>
public sealed class WikiAddress : Observable
{
    public string Url { get; set => Set(ref field, value); } = "";
    public bool Testing { get; internal set => Set(ref field, value); }
    public Many<WikiCheck> Checks { get; internal set => Set(ref field, value); } = [];
    public bool Ready => !Testing && !string.IsNullOrWhiteSpace(Url);
}

/// <summary>
/// The steward's wiki: the page that is open, and what the person does to pages. The list of them comes with the steward's view (<see cref="StewardView.Wiki"/>).
/// The files are what counts: the person changes them elsewhere too, so a page is saved over the text it was begun from, and the server refuses it when that is no longer what is there.
/// </summary>
public sealed class WikiStore(StewardStore steward) : Observable, IStreamListener
{
    private const string At = "/api/steward/wiki/page";

    private int reads;

    public AppStore Root => steward.Root;

    /// <summary>The page that is open, by its path; null for none.</summary>
    public string? Name { get; private set => Set(ref field, value); }
    public Loadable<WikiPage> Read { get; private set => Set(ref field, value); } = new Loadable<WikiPage>.Idle();
    public WikiPage? Page => Read.Value;

    // MARK: The list

    private const string FoldedAt = "janus.wikiFolded";

    /// <summary>The kinds whose pages are folded away on this computer. The journal is until the person opens it: it has a page a day.</summary>
    public Many<string> Folded { get; private set => Set(ref field, value); } =
        steward.Root.Services.Defaults[FoldedAt].IsNull ? ["journal"] : [.. steward.Root.Services.Defaults.Strings(FoldedAt)];

    /// <summary>Fold the pages of <paramref name="kind"/>, or list them.</summary>
    public void Fold(string kind)
    {
        Folded = SidebarModel.Turned(Folded, kind);
        Root.Services.Defaults.Set(FoldedAt, Json.List(Folded.Select(f => (Json)f)));
    }

    // MARK: Reading

    /// <summary>Show a page in the panel, by its path or any of its names.</summary>
    public Task Open(string page)
    {
        steward.Tab = StewardTab.Wiki;
        if (Name != page) (Name, Read) = (page, new Loadable<WikiPage>.Idle());
        return Load();
    }

    /// <summary>Read the open page. One that is gone (deleted here or in another editor) is closed; that is said when the person was just opening it.</summary>
    public async Task Load()
    {
        if (Name is not { } name) return;
        var (n, first) = (++reads, Read.Value is null);
        if (first) Read = new Loadable<WikiPage>.Loading();
        try
        {
            var page = new WikiPage(await Root.Api.Get($"{At}?name={Api.Q(name)}"));
            if (n == reads) (Name, Read) = (page.Name, new Loadable<WikiPage>.Loaded(page));
        }
        catch (ApiException e)
        {
            if (n != reads) return;
            if (e.Status == 404)
            {
                Close();
                if (first) Root.Show(e.Message);
            }
            else if (first) Read = new Loadable<WikiPage>.Failed(Problem.Of(e) with { Context = L.Text("读取这一页失败") });
            else Root.Fail(e, L.Text("读取这一页失败"), "wiki page", Load);
        }
    }

    public Task Heard(IReadOnlyList<StreamNotice> notices) => notices.Any(n => n is StreamNotice.Thing(StreamNotice.Things.Steward)) ? ReadAll() : Task.CompletedTask;

    public Task ReadAll() => Load();

    /// <summary>No page is open.</summary>
    public void Close()
    {
        reads++;
        (Name, Read) = (null, new Loadable<WikiPage>.Idle());
    }

    // MARK: Changing

    /// <summary>Save the whole of a page as the person changed it from <paramref name="was"/>; whether the server took it.</summary>
    public async Task<bool> Save(WikiPage was, string text) =>
        await Change(api => api.Put(At, Json.Of(("name", was.Name), ("text", text), ("base", was.Text))), L.Text("没存上")) is not null;

    /// <summary>Start a page of <paramref name="kind"/> and open it; whether the server took it.</summary>
    public async Task<bool> Create(string title, string kind)
    {
        if (await Root.Mutate(api => api.Put(At, Json.Of(("name", title.Trim()), ("kind", kind))), L.Text("没建成"), steward.Load) is not { } made) return false;
        await Open(made["name"].String ?? title);
        return true;
    }

    /// <summary>Delete a page once the person said so.</summary>
    public async Task Delete(WikiPage page)
    {
        if (!await Root.Services.Effects.Ask(new(L.Text($"删除「{page.Title}」？"), L.Text("管家之后不再用它；历史里还留着。"), L.Text("删除")))) return;
        await Root.Mutate(async api =>
        {
            var answer = await api.Delete($"{At}?name={Api.Q(page.Name)}");
            // Closed before anything reads it again, which would say that it is gone.
            if (Name == page.Name) Close();
            return answer;
        }, L.Text("没删掉"), steward.Load);
    }

    /// <summary>Put a page back as it was before <paramref name="edit"/>.</summary>
    public async Task Undo(WikiPage page, WikiEdit edit)
    {
        if (await Change(api => api.Post(At + "/restore", Json.Of(("name", page.Name), ("commit", edit.Commit))), L.Text("没撤销成")) is not null) Root.Show(L.Text("已撤销"));
    }

    /// <summary>Have what came in looked over now.</summary>
    public Task Organize() => Root.Mutate(api => api.Post("/api/steward/organize", Json.Of()), L.Text("没开始归纳"), steward.Load);

    private Task<Json?> Change(Func<Api, Task<Json>> ask, string failed) => Root.Mutate(ask, failed, () => Task.WhenAll(steward.Load(), Load()));

    // MARK: Syncing

    /// <summary>As long as the service may take, with the time to sign in to Git in a window of its own.</summary>
    private static readonly TimeSpan Connecting = TimeSpan.FromMinutes(7), Syncing = TimeSpan.FromMinutes(8);

    private const string Remote = "/api/steward/wiki/remote";

    /// <summary>The address being filled in; null while the person is at none.</summary>
    public WikiAddress? Address { get; set => Set(ref field, value); }

    /// <summary>Test the address filled in; the wiki syncs with it from then on when all of it passes.</summary>
    public async Task Connect()
    {
        if (Address is not { Ready: true } address) return;
        address.Testing = true;
        Root.Services.Effects.LetInFront();
        var said = await Root.Mutate(api => api.Post(Remote, Json.Of(("url", address.Url.Trim())), Connecting), L.Text("没测成"), steward.Load);
        address.Testing = false;
        if (said is null) return;
        address.Checks = [.. said["checks"].Array.Select(WikiCheck.Of)];
        if (said["connected"].Truthy && Address == address) Address = null;
    }

    public Task Sync()
    {
        Root.Services.Effects.LetInFront();
        return Root.Mutate(api => api.Post(Remote + "/sync", Json.Of(), Syncing), L.Text("没同步成"), steward.Load);
    }

    /// <summary>Tell it what it asks (<see cref="WikiRemote.Ask"/>).</summary>
    public Task Answer(string choice) => Root.Mutate(api => api.Post(Remote + "/answer", Json.Of(("choice", choice)), Syncing), L.Text("没同步成"), steward.Load);

    /// <summary>Stop syncing once the person said so; what is in the repository stays.</summary>
    public async Task Disconnect(WikiRemote remote)
    {
        if (await Root.Services.Effects.Ask(new(L.Text("不再同步 Wiki？"), remote.DisconnectNote, remote.Disconnect))) await Root.Mutate(api => api.Delete(Remote), L.Text("没断开"), steward.Load);
    }

    // MARK: Elsewhere

    /// <summary>Open a page's file in Obsidian, which has it in a vault once the person opened the wiki's folder as one.</summary>
    public void Obsidian(WikiPage page)
    {
        if (!Root.Services.Effects.OpenInObsidian(new($"obsidian://open?path={Uri.EscapeDataString(page.Path)}"))) Root.Show(L.Text("没找到 Obsidian：装上后把这个文件夹作为仓库打开"));
    }
}
