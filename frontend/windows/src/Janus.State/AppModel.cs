using Janus.Base;
using Janus.Platform;
using Janus.Wire;

namespace Janus.State;

/// <summary>The backend and, while it serves, the stores the pages read.</summary>
public sealed class AppModel : Observable
{
    private readonly Func<Uri, Api> reach;

    /// <param name="reach">The API of the service at an address.</param>
    public AppModel(Backend backend, AppServices services, Func<Uri, Api> reach)
    {
        (Backend, this.reach) = (backend, reach);
        Services = services with { Effects = new PatientEffects(services.Effects, words => Stores?.Root.Show(words)) { Diagrams = services.Diagrams } };
        // Only a ready server has stores: when it stops serving they are closed, so nothing reads the dead server, and the window goes back to the start-up page
        // with its retry.
        backend.Changed += _ =>
        {
            if (backend.Now is Backend.Phase.Ready || Stores is not { } stores) return;
            Stores = null;
            stores.Close();
        };
    }

    public Backend Backend { get; }
    public AppServices Services { get; }

    /// <summary>Set when the server answers; the window shows the pages while there are some.</summary>
    public AppStores? Stores { get; private set => Set(ref field, value); }

    /// <summary>Look for the service or start it, and read what it has. Again after a failure.</summary>
    public async Task Start()
    {
        await Backend.Start();
        if (Backend.Now is not Backend.Phase.Ready) return;
        var stores = new AppStores(reach(Backend.Url), Services, Backend.Notice);
        Stores = stores;
        await stores.Root.Boot();
    }

    /// <summary>The running service is another release, or does not answer: end it and start this app's own.</summary>
    public async Task StopRunningAndStart()
    {
        await Backend.StopRunning();
        await Start();
    }

    /// <summary>Whether the app may quit: the service is not its own and goes on without it, quitting cuts off nothing to ask about, or the person agrees to interrupt it.</summary>
    /// <param name="come">Brings the window forward, for the question to be seen.</param>
    public async Task<bool> MayQuit(Action come)
    {
        if (!Backend.Owned || Stores is not { } stores || await stores.Root.AskedToQuit() is not { } words) return true;
        come();
        return await Services.Effects.Ask(new(L.Text("退出 Janus？"), words, L.Text("退出")));
    }

    private const string ToldOfTray = "janus.trayTold";

    /// <summary>Whether the window may be put away, with the app going on by the clock. Said once, before the first time: nothing else would tell a person who closes it that Janus still runs.</summary>
    public async Task<bool> MayPutAway()
    {
        if (Services.Defaults.Bool(ToldOfTray)) return true;
        if (!await Services.Effects.Ask(new(L.Text("Janus 会在后台继续运行"), L.Text("关掉窗口后，任务和对话照常进行，有事等你时会通知你。图标在任务栏右边，看不到就点那里的「^」：点它打开窗口，右键选「退出 Janus」才会停下。"), L.Text("关闭窗口")))) return false;
        Services.Defaults.Set(ToldOfTray, true);
        return true;
    }

    private const string UpdatedPutAway = "janus.updatedPutAway";

    /// <summary>How long after it ended the app may still be opened by the update. The installer's test sees it back within 20 seconds, also when a file in use has
    /// Velopack try for ten first; a slow computer has Velopack wait up to a minute for the app to end, and copies and scans the files longer.</summary>
    private static readonly TimeSpan UpdateOpensWithin = TimeSpan.FromMinutes(3);

    /// <summary>An update ends the app and opens it again: when it ended with its window put away is kept until then.</summary>
    public void EndForUpdate(bool putAway, double nowMs) => Services.Defaults.Set(UpdatedPutAway, putAway ? nowMs : Json.Null);

    /// <summary>Whether the window stays put away as the app opens: an update opened it, not the person. Asked once: the next time it is the person again. So it is
    /// when the update did not open it, and whenever the time kept says nothing sure (the clock was set back): a window that does not come looks broken.</summary>
    public bool OpensPutAway(double nowMs)
    {
        var ended = Services.Defaults.Double(UpdatedPutAway);
        Services.Defaults.Set(UpdatedPutAway, Json.Null);
        return nowMs - ended is >= 0 and var ms && ms <= UpdateOpensWithin.TotalMilliseconds;
    }

    /// <summary>The app is ending: nothing more is read, and the service it started stops.</summary>
    public void Close()
    {
        Services.Notifier.Close();
        Stores?.Close();
        Backend.Stop();
    }
}
