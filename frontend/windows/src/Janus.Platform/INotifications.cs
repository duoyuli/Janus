namespace Janus.Platform;

/// <summary>The system's notifications. The app's own are Windows' (`WindowsNotifications`); the end-to-end driver's are kept in memory, so a test shows none on the machine it runs on.</summary>
public interface INotifications
{
    /// <summary>The person clicked the one with this key. Said on the window's thread.</summary>
    event Action<string>? Clicked;

    void Post(string key, string title, string text);
    /// <summary>Take back what was posted under <paramref name="key"/>, wherever the system keeps it now.</summary>
    void TakeBack(string key);
}
