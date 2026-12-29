using Velopack;
using Velopack.Locators;
using Velopack.Logging;
using Velopack.Sources;

namespace Janus.Platform;

/// <summary>Updates through Velopack, which installed the app: it keeps the packages, puts a difference on the one before, and its `Update.exe` swaps the
/// folder once the app has ended. Which release that is, `Releases` says and not Velopack: a channel is Janus's own.</summary>
public sealed class VelopackInstaller(HttpClient http, IVelopackLocator locator) : IUpdateInstaller
{
    /// <summary>The app that is running, when it is an installed one.</summary>
    public static VelopackInstaller? Running(HttpClient http) => VelopackLocator.Current is { CurrentlyInstalledVersion: not null } here ? new(http, here) : null;

    public long Size(UpdateRelease release) => release.Difference is { } difference && Base(difference) is not null ? difference.Size : release.Full.Size;

    /// <summary>The package of the version <paramref name="difference"/> is from, when it is the one installed and still here. On another one it would give a
    /// broken package.</summary>
    private VelopackAsset? Base(UpdateFile difference) =>
        locator.CurrentlyInstalledVersion?.ToString() != difference.From ? null
            : Packages().Where(p => p.EndsWith("-full.nupkg", StringComparison.OrdinalIgnoreCase)).Select(Read).FirstOrDefault(p => p?.Version == locator.CurrentlyInstalledVersion);

    private static VelopackAsset? Read(string package)
    {
        try { return VelopackAsset.FromNupkgNoChecksum(package); }
        catch (Exception e) when (e is IOException or InvalidDataException or UnauthorizedAccessException) { return null; }
    }

    private IEnumerable<string> Packages() => locator.PackagesDir is { } folder && Directory.Exists(folder) ? Directory.EnumerateFiles(folder, "*.nupkg") : [];

    // Velopack compares the SHA-256 letter by letter with one in capitals; the list has it in small letters.
    private static VelopackAsset Asset(UpdateFile file, UpdateRelease release) => new()
    {
        PackageId = "Janus", Version = SemanticVersion.Parse(Versions.OfPackage(release.Version)!), FileName = file.Name, SHA256 = file.Sha256.ToUpperInvariant(), Size = file.Size,
        Type = file.From is null ? VelopackAssetType.Full : VelopackAssetType.Delta,
    };

    public async Task Bring(UpdateRelease release, Action<double> done, CancellationToken stop)
    {
        // Velopack takes a package that is here already as it is, whatever is in it.
        Drop();
        var from = release.Difference is { } difference ? Base(difference) : null;
        var update = new UpdateInfo(Asset(release.Full, release), isDowngrade: false, from, from is null ? null : [Asset(release.Difference!, release)]);
        var manager = new UpdateManager(new Source(http, release), new UpdateOptions(), locator);
        await Task.Run(() => manager.DownloadUpdatesAsync(update, percent => done(percent / 100.0), stop), stop);
    }

    /// <summary>What was brought before and not installed goes.</summary>
    private void Drop()
    {
        foreach (var package in Packages().ToList())
        {
            if (Read(package) is { } read && read.Version <= locator.CurrentlyInstalledVersion) continue;
            try { File.Delete(package); }
            catch (Exception e) when (e is IOException or UnauthorizedAccessException) { throw new UpdateException(e.Message); }
        }
    }

    /// <summary>Without windows of its own: the app says how it went once it is open again.</summary>
    public void Replace(UpdateRelease release) =>
        new UpdateManager(new Source(http, release), new UpdateOptions(), locator).WaitExitThenApplyUpdates(Asset(release.Full, release), silent: true, restart: true);

    /// <summary>The files of one release, where GitHub has them.</summary>
    private sealed class Source(HttpClient http, UpdateRelease release) : IUpdateSource
    {
        public Task<VelopackAssetFeed> GetReleaseFeed(IVelopackLogger logger, string? appId, string channel, Guid? stagingId = null, VelopackAsset? latestLocalRelease = null) =>
            Task.FromResult(new VelopackAssetFeed());

        public Task DownloadReleaseEntry(IVelopackLogger logger, VelopackAsset releaseEntry, string localFile, Action<int> progress, CancellationToken cancelToken = default) =>
            (releaseEntry.FileName == release.Full.Name ? release.Full : release.Difference!).Fetch(http, localFile, part => progress((int)(part * 100)), cancelToken);
    }
}
