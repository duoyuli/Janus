using System.Text;
using Janus.Base;
using Janus.Wire;

namespace Janus.State;

/// <summary>What every page shares: the setup objects, the sidebar's records, the page shown, what went wrong. Everything is read from
/// the orchestrator; nothing here is the source of truth. Used on the window's thread only: what is awaited here goes on there.</summary>
public sealed partial class AppStore(Api api, AppServices services) : Observable, IProblemHost, ISheetHost
{
    private readonly ReadOrder order = new();
    private readonly CancellationTokenSource closed = new();

    /// <summary>The app let this store go: nothing more is read.</summary>
    internal bool Closed => closed.IsCancellationRequested;

    public Api Api { get; } = api;
    public AppServices Services { get; } = services;

    /// <summary>What the service says of itself (`GET /api/meta`).</summary>
    public Json Meta { get; private set => Set(ref field, value); } = Json.Null;

    /// <summary>The setup objects; `null` until they were read once.</summary>
    public Setup? Setup { get; private set => Set(ref field, value); }
    private Setup Known => Setup ?? Setup.Empty;

    public Employee? Employee(string id) => Known.Employees.FirstOrDefault(e => e.Id == id);
    public Project? Project(string id) => Known.Projects.FirstOrDefault(p => p.Id == id);
    public IReadOnlyList<Project> Projects => Known.Projects;
    public Preset? Preset(string id) => Known.Presets.FirstOrDefault(p => p.Id == id);
    public Json? Agent(string id) => Known.Agents.FirstOrDefault(a => a["id"].Str == id);

    /// <summary>The digital employees' pictures.</summary>
    public Pictures Pictures { get; } = new();

    /// <summary>The projects with what was done in them lately, the temporary chats and what waits or works (`GET /api/sidebar`).</summary>
    public SidebarView Sidebar { get; private set => Set(ref field, value); } = SidebarView.Empty;

    /// <summary>What everything waits on the person for.</summary>
    public InboxModel Inbox => field ??= new(this);
    public int Pending => Inbox.View.Pending.Count;

    /// <summary>How many times the lists were read: a page with a list of its own reads it again with these.</summary>
    public int ListsReads { get; private set => Set(ref field, value); }

    /// <summary>Why the server is not on its configured address, if it is not.</summary>
    public string? ServerNotice { get; init; }

    /// <summary>Stop what the store does on its own: its server stopped serving, and the app lets it go.</summary>
    public void Close()
    {
        closed.Cancel();
        Inbox.Close();
        listeners.Clear();
    }

    // MARK: Reading

    /// <summary>Everything, once, then the first page and the stream.</summary>
    public async Task Boot()
    {
        if (Services.Diagrams is { } diagrams) diagrams.Reads = async () => Encoding.UTF8.GetString(await Api.Data("/api/diagram-page"));
        await Task.WhenAll(LoadMeta(), LoadSetup(), LoadSidebar());
        if (closed.IsCancellationRequested) return;
        // What needs the person comes first.
        if (Screen is null) Present(Pending > 0 ? new Screen.Inbox() : new Screen.Start(StartPlace.Anywhere));
        OpenGuideIfNew();
        following = Follow();
    }

    /// <summary>Whether this system has <paramref name="feature"/> for Janus (`system.features` of `GET /api/meta`): what it has not is not offered.</summary>
    public bool Has(string feature) => Meta["system"]["features"][feature].Truthy;

    private Task LoadMeta() => Read("meta", "/api/meta", null, j => Meta = j);

    public Task LoadSetup() => Read("setup", "/api/setup", L.Text("读取设置失败"), j =>
    {
        var setup = new Setup(j);
        _ = Pictures.Follow(setup.Employees, Api, closed.Token);
        Setup = setup;
    });

    public async Task LoadSidebar()
    {
        await Task.WhenAll(
            Read("sidebar", "/api/sidebar", L.Text("读取侧栏失败"), j => Sidebar = moves.On(new(j))),
            Inbox.Refresh());
        ListsReads++;
        foreach (var listener in listeners.ToArray()) await listener.Store.ListsRead();
    }

    /// <summary>Read <paramref name="path"/> and <paramref name="take"/> what it answers, unless a newer read of <paramref name="key"/> already put its own in. A failure shows as a problem under
    /// <paramref name="context"/>, whose 「重试」 reads it again; it goes once the read works. Whether it was read.</summary>
    public async Task<bool> Read(string key, string path, string? context, Action<Json> take)
    {
        var n = order.Begin(key);
        try
        {
            var answer = await Api.Get(path, stop: closed.Token);
            if (order.Land(key, n))
            {
                ReadWorked(key);
                take(answer);
            }
            return true;
        }
        catch (OperationCanceledException)
        {
            return false;
        }
        catch (ApiException e)
        {
            if (!order.Superseded(key, n)) Fail(e, context, key, () => Read(key, path, context, take));
            return false;
        }
    }

    /// <summary>What to ask the person before quitting cuts something off, as the server says now rather than the lists, which may lag; null: just quit. No answer counts as work.</summary>
    public async Task<string?> AskedToQuit()
    {
        string? cutsOff;
        try { cutsOff = (await Api.Get("/api/meta", TimeSpan.FromSeconds(3)))["quitCutsOff"].String; }
        catch (ApiException) { cutsOff = "work"; }
        return cutsOff switch
        {
            null => null,
            "consolidation" => L.Text("你开始的项目记忆整理还没完成。退出会中断它，没整理的留给下一次。"),
            _ => L.Text("还有任务或对话在跑。退出会中断它们；下次打开 Janus 时，任务自动接着做。"),
        };
    }

    /// <summary>What Ctrl+Z takes back.</summary>
    public UndoStack Undoing { get; } = new();

    // MARK: Toast

    /// <summary>A word on something done, shown for a moment.</summary>
    public string? Toast { get; private set => Set(ref field, value); }
    /// <summary>What 「撤销」 of that word does, where what it says was done can be taken back.</summary>
    public Func<Task>? ToastUndo { get; private set => Set(ref field, value); }
    private int toasts;

    public void Show(string words) => Show(words, null);

    /// <param name="undo">Takes back what was done: the word then has 「撤销」.</param>
    public async void Show(string words, Func<Task>? undo)
    {
        (ToastUndo, Toast) = (undo, words);
        var mine = ++toasts;
        await Task.Delay(3400);
        if (mine == toasts) (Toast, ToastUndo) = (null, null);
    }

    /// <summary>「撤销」 on the word, which goes at once: a second click finds nothing to take back.</summary>
    public Task UndoToast()
    {
        if (ToastUndo is not { } undo) return Task.CompletedTask;
        (Toast, ToastUndo) = (null, null);
        return undo();
    }
}
