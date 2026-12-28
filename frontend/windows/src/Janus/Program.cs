using Microsoft.UI.Dispatching;
using Microsoft.UI.Xaml;

namespace Janus.App;

public static class Program
{
    [STAThread]
    public static void Main()
    {
        WinRT.ComWrappersSupport.InitializeComWrappers();
        Application.Start(started =>
        {
            // What a store awaits goes on on the window's thread.
            SynchronizationContext.SetSynchronizationContext(new DispatcherQueueSynchronizationContext(DispatcherQueue.GetForCurrentThread()));
            _ = new App();
        });
    }
}
