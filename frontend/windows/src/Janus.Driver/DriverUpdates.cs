using Janus.Base;
using Janus.Platform;

namespace Janus.Driver;

/// <summary>The updates of an app a test drives. It asks nobody, unless `JANUS_E2E_UPDATES` names releases of the test's own: a JSON object with `releases` (what
/// answers as GitHub's API of the repository) and `version` (what the app takes itself for, else its own), `folder` where what that changed is written, and `keys` they are signed with, which an app packed with keys of its own does not take. It then finds, fetches and checks for
/// real; the swap is only noted (`Installed`), unless `install` says it is an installed app to be replaced.</summary>
public sealed class DriverUpdates : IUpdateInstaller
{
    private readonly HttpClient http = new();
    private readonly string folder = Path.Combine(Path.GetTempPath(), $"janus-driver-updates-{Environment.ProcessId}");

    /// <summary>The version the app would have been replaced with.</summary>
    public string? Installed { get; private set; }

    public Updater Of(string? said, UpdateKeys? packed, string version, string appFolder, Defaults defaults)
    {
        var j = said is { Length: > 0 } ? Json.Parse(said) : Json.Null;
        if (!Uri.TryCreate(j["releases"].Str, UriKind.Absolute, out var releases)) return new(version, appFolder, defaults);
        // What is installed is what the packages are compared with, so an app that is replaced says its own version.
        IUpdateInstaller installer = j["install"].Truthy ? VelopackInstaller.Running(http) ?? throw new InvalidOperationException("not an installed app") : this;
        return new(j["version"].String ?? version, j["folder"].String ?? appFolder, defaults, new(http, releases, packed ?? new(j["keys"].Array.Select(k => k.Str))), installer, new() { First = TimeSpan.FromDays(1), Quiet = TimeSpan.FromSeconds(2) });
    }

    public long Size(UpdateRelease release) => release.Full.Size;

    public async Task Bring(UpdateRelease release, Action<double> done, CancellationToken stop)
    {
        Directory.CreateDirectory(folder);
        await release.Full.Fetch(http, Path.Combine(folder, release.Full.Name), done, stop);
    }

    public void Replace(UpdateRelease release)
    {
        Installed = release.Version;
        Directory.Delete(folder, recursive: true);
    }
}
