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
        (Backend, Services, this.reach) = (backend, services, reach);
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

    /// <summary>Whether the app may quit: the service is not its own and goes on without it, nothing is at work, or the person agrees to interrupt it.</summary>
    public async Task<bool> MayQuit() =>
        !Backend.Owned || Stores is not { } stores || !await stores.Root.AtWork()
        || await Services.Effects.Ask(new(L.Text("退出 Janus？"), L.Text("还有任务或对话在跑。退出会中断它们；下次打开 Janus 时，任务自动接着做。"), L.Text("退出")));

    /// <summary>The app is ending: nothing more is read, and the service it started stops.</summary>
    public void Close()
    {
        Services.Notifier.Close();
        Stores?.Close();
        Backend.Stop();
    }
}
