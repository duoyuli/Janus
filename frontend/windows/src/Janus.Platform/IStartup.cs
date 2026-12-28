namespace Janus.Platform;

/// <summary>Whether Windows opens Janus when the person signs in: turned off in Windows' own settings (<see cref="Blocked"/>) only the person turns it on again, there.</summary>
public enum Startup { Off, On, Blocked }

/// <summary>Opening Janus with Windows. The app's own is `WindowsStartup`; the end-to-end driver's keeps it in memory, so a test leaves the machine as it is.</summary>
public interface IStartup
{
    Startup Now { get; }
    /// <summary>Throws when Windows does not let it be written.</summary>
    void Set(bool on);
    /// <summary>Windows' own list of what opens at sign-in.</summary>
    void OpenSettings();
}
