using System.Runtime.InteropServices;
using System.Security.Cryptography;
using System.Text;
using Janus.Platform;
using Microsoft.UI.Dispatching;
using Windows.UI.Notifications;

namespace Janus.Shell;

/// <summary>Windows' notifications, from <see cref="NotificationId.Name"/>. The Windows App SDK's own are not for an app that carries its runtime (`AppNotificationManager.IsSupported` says no there).
/// Windows may refuse any of these calls (the person turned Janus's off, a policy): the app goes on without.</summary>
public sealed class WindowsNotifications : INotifications
{
    private const string Group = "janus";
    private readonly DispatcherQueue queue = DispatcherQueue.GetForCurrentThread();
    private readonly ToastNotifier? toasts;
    /// <summary>Kept while they stand: a click is told to the object that was shown.</summary>
    private readonly Dictionary<string, ToastNotification> standing = [];

    public WindowsNotifications()
    {
        toasts = Try(() => ToastNotificationManager.CreateToastNotifier(NotificationId.Name));
        // What an app that crashed left behind opens nothing any more.
        Try(() =>
        {
            ToastNotificationManager.History.Clear(NotificationId.Name);
            return true;
        });
    }

    public event Action<string>? Clicked;

    public void Post(string key, string title, string text)
    {
        if (toasts is null) return;
        Try(() =>
        {
            var said = ToastNotificationManager.GetTemplateContent(ToastTemplateType.ToastText02);
            var lines = said.GetElementsByTagName("text");
            lines[0].InnerText = title;
            lines[1].InnerText = text;
            var toast = new ToastNotification(said) { Tag = Tag(key), Group = Group };
            // Said on a thread of Windows'.
            toast.Activated += (_, _) => queue.TryEnqueue(() =>
            {
                standing.Remove(key);
                Clicked?.Invoke(key);
            });
            standing[key] = toast;
            toasts.Show(toast);
            return true;
        });
    }

    public void TakeBack(string key)
    {
        if (!standing.Remove(key)) return;
        Try(() =>
        {
            ToastNotificationManager.History.Remove(Tag(key), Group, NotificationId.Name);
            return true;
        });
    }

    /// <summary>A key may be longer than the 64 letters Windows takes.</summary>
    private static string Tag(string key) => Convert.ToHexString(SHA256.HashData(Encoding.UTF8.GetBytes(key)))[..32];

    private static T? Try<T>(Func<T> ask)
    {
        try { return ask(); }
        catch (Exception e) when (e is COMException or UnauthorizedAccessException or InvalidOperationException or ArgumentException) { return default; }
    }
}
