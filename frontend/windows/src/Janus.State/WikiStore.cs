using Janus.Base;
using Janus.Wire;

namespace Janus.State;

/// <summary>「改「…」」: the Markdown of a page, as it was when the person began.</summary>
public sealed record WikiSheet(WikiPage Page) : Sheet("wiki-page");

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

    public Task Heard(StreamNotice notice) => notice is StreamNotice.Thing(StreamNotice.Things.Steward) ? ReadAll() : Task.CompletedTask;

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

    // MARK: Elsewhere

    /// <summary>Open a page's file in Obsidian, which has it in a vault once the person opened the wiki's folder as one.</summary>
    public void Obsidian(WikiPage page)
    {
        if (!Root.Services.Effects.OpenInObsidian(new($"obsidian://open?path={Uri.EscapeDataString(page.Path)}"))) Root.Show(L.Text("没找到 Obsidian：装上后把这个文件夹作为仓库打开"));
    }
}
