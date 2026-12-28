using Janus.Platform;

namespace Janus.Driver;

/// <summary>Opening at sign-in for an app a test drives: kept in memory, so the machine's own list stays as it is.</summary>
public sealed class DriverStartup : IStartup
{
    public Startup Now { get; private set; }
    public void Set(bool on) => Now = on ? Startup.On : Startup.Off;
    public void OpenSettings() { }
}
