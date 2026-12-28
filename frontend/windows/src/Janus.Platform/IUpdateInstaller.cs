namespace Janus.Platform;

/// <summary>What brings an update to this computer and puts it in the app's place: Velopack's in an installed app, a test's own otherwise.</summary>
public interface IUpdateInstaller
{
    /// <summary>How many bytes are fetched for <paramref name="release"/>, given what is here.</summary>
    long Size(UpdateRelease release);
    /// <summary>Fetch it and hold it to its SHA-256. <paramref name="done"/> hears how much of it is here, 0 to 1, on any thread. Nothing is left of one that
    /// did not pass.</summary>
    Task Bring(UpdateRelease release, Action<double> done, CancellationToken stop);
    /// <summary>Start what waits for this app to end, puts <paramref name="release"/> in its place and opens it; the old one stays and is opened when that fails.</summary>
    void Replace(UpdateRelease release);
}
