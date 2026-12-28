using System.Collections;
using Janus.Base;
using Janus.Platform;
using Microsoft.UI.Dispatching;
using Microsoft.UI.Xaml;
using Velopack;

namespace Janus.App;

public static class Program
{
    [STAThread]
    public static void Main()
    {
        // First of all: the installer, the updater and the uninstaller run this program with arguments of their own, and it ends here. An
        // update waiting on the disk is not installed by opening the app: when it is, is `Updater`'s to say.
        VelopackApp.Build().SetAutoApplyOnStartup(false)
            .OnBeforeUninstallFastCallback(_ =>
            {
                InstalledApps.ForgetLogin(Environment.ProcessPath!);
                InstalledApps.ForgetNotifications(Environment.ProcessPath!);
            }).Run();
        var env = Environment.GetEnvironmentVariables().Cast<DictionaryEntry>().ToDictionary(v => (string)v.Key, v => (string)v.Value!, StringComparer.OrdinalIgnoreCase);
        using var only = OnlyOne.Claim(JanusHome.Current(env).Path);
        if (only is null) return;
        WinRT.ComWrappersSupport.InitializeComWrappers();
        Application.Start(started =>
        {
            // What a store awaits goes on on the window's thread.
            SynchronizationContext.SetSynchronizationContext(new DispatcherQueueSynchronizationContext(DispatcherQueue.GetForCurrentThread()));
            _ = new App(env, only);
        });
    }
}
