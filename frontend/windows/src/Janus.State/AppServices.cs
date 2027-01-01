using Janus.Base;
using Janus.Platform;

namespace Janus.State;

/// <summary>What the stores and the pages reach the system through, built once by the composition root.</summary>
/// <param name="Startup">Opening with Windows; null where that cannot be, as for an app run from source.</param>
/// <param name="Version">This app's release; "0" when it runs from source.</param>
public sealed record AppServices(ISystemEffects Effects, Defaults Defaults, string Version = "0", IStartup? Startup = null)
{
    /// <summary>Tells the person of what newly waits, outside the window.</summary>
    public Notifier Notifier { get; init; } = new();

    /// <summary>Draws the diagrams in what agents write; null where nothing does.</summary>
    public Diagrams? Diagrams { get; init; }

    private const string SendKeyName = "janus.sendKey";

    /// <summary>Which key sends what is typed in a composer, as the person chose in the settings.</summary>
    public SendKey SendKey
    {
        get => ((Json)Defaults.String(SendKeyName)).Named(SendKey.Enter);
        set => Defaults.Set(SendKeyName, value.ToString());
    }

    /// <summary>The app's own updates; one that does not update itself says so there.</summary>
    public Updater Updater { get; init; } = new(Version, AppContext.BaseDirectory, Defaults);
}
