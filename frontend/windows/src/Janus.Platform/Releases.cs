using System.Net;
using System.Security.Cryptography;
using System.Text.RegularExpressions;
using Janus.Base;

namespace Janus.Platform;

/// <summary>A file of a release, held to its size and SHA-256.</summary>
/// <param name="From">For a difference: the version, in the packages' form, it is the difference from.</param>
public sealed record UpdateFile(string Name, string Sha256, long Size, Uri Url, string? From = null)
{
    /// <summary>Fetch it into <paramref name="path"/>. One of another size or sum than the release says is not kept.</summary>
    /// <param name="done">Hears how much of it is here, 0 to 1.</param>
    public async Task Fetch(HttpClient http, string path, Action<double> done, CancellationToken stop)
    {
        // A connection that has gone quiet ends the download; a slow one does not.
        using var quiet = CancellationTokenSource.CreateLinkedTokenSource(stop);
        quiet.CancelAfter(Patience);
        using var sum = IncrementalHash.CreateHash(HashAlgorithmName.SHA256);
        long here = 0;
        using (var answer = await http.GetAsync(Url, HttpCompletionOption.ResponseHeadersRead, quiet.Token))
        {
            answer.EnsureSuccessStatusCode();
            await using var from = await answer.Content.ReadAsStreamAsync(quiet.Token);
            await using var into = File.Create(path);
            var buffer = new byte[128 * 1024];
            // More than was said is not it: the rest is not waited for.
            while (here <= Size && await from.ReadAsync(buffer, quiet.Token) is var n and > 0)
            {
                quiet.CancelAfter(Patience);
                here += n;
                sum.AppendData(buffer, 0, n);
                await into.WriteAsync(buffer.AsMemory(0, n), quiet.Token);
                done(Math.Min(1, (double)here / Size));
            }
        }
        if (here == Size && Convert.ToHexString(sum.GetHashAndReset()).Equals(Sha256, StringComparison.OrdinalIgnoreCase)) return;
        File.Delete(path);
        throw new UpdateException(L.Text("下载到的文件不完整，或者和发布的不一样，没有装上"));
    }

    private static readonly TimeSpan Patience = TimeSpan.FromMinutes(2);
}

/// <summary>A release this computer can update to: all of it, and what differs from the one before when there is that.</summary>
public sealed record UpdateRelease(string Version, UpdateFile Full, UpdateFile? Difference, string Notes, Uri? Page);

/// <summary>Why an update was not taken, in words for the person.</summary>
public sealed class UpdateException(string message) : Exception(message);

/// <summary>Janus's releases on GitHub.</summary>
/// <param name="api">GitHub's API of the repository.</param>
/// <param name="keys">Who may say what a release is made of: whoever can change a release cannot sign for it.</param>
public sealed partial class Releases(HttpClient http, Uri api, UpdateKeys keys)
{
    /// <summary>What scripts/package.py says of the files of a release for Windows.</summary>
    private const string Manifest = "releases.win.json", Signature = Manifest + ".sig";

    /// <summary>The release to update to, if there is one, and on RC a stable version newer than the one running when there is no newer candidate. A release
    /// without files for Windows counts as none: the Mac's is not held up by it.</summary>
    public async Task<(UpdateRelease? Release, string? NewerStable)> Find(Channel channel, string current, CancellationToken stop)
    {
        // GitHub's latest release is never a prerelease.
        if (channel == Channel.Stable) return (await Usable(await Get("releases/latest", stop), channel, current, stop), null);
        // The tags are all there is in one answer; a page of releases may hold none of RC.
        var versions = (await Get("git/matching-refs/tags/v", stop))?.Array.Select(t => t["ref"].Str["refs/tags/v".Length..]).ToList() ?? [];
        // Two at most, so a check every five minutes stays inside the 60 requests an hour GitHub answers without an account.
        var candidates = versions.Where(v => Channel.Rc.Carries(v) && Versions.IsNewer(v, current)).Order(Comparer<string>.Create((a, b) => Versions.IsNewer(a, b) ? -1 : Versions.IsNewer(b, a) ? 1 : 0)).Take(2);
        foreach (var version in candidates)
            // A tag has no release while it is being built, or when that failed.
            if (await Usable(await Get($"releases/tags/v{version}", stop), channel, current, stop) is { } found) return (found, null);
        if (!versions.Any(v => Channel.Stable.Carries(v) && Versions.IsNewer(v, current))) return (null, null);
        return (null, await Get("releases/latest", stop) is { } latest && ForWindows(latest) is not null && Version(latest) is var stable && Versions.IsNewer(stable, current) ? stable : null);
    }

    private static string Version(Json release) => release["tag_name"].Str is ['v', .. var version] ? version : release["tag_name"].Str;

    private static Uri? ForWindows(Json release) => release["draft"].Truthy ? null : Assets(release).GetValueOrDefault(Manifest);

    private static Dictionary<string, Uri> Assets(Json release)
    {
        var found = new Dictionary<string, Uri>(StringComparer.Ordinal);
        foreach (var asset in release["assets"].Array)
            if (Uri.TryCreate(asset["browser_download_url"].Str, UriKind.Absolute, out var url)) found[asset["name"].Str] = url;
        return found;
    }

    private async Task<UpdateRelease?> Usable(Json? release, Channel channel, string current, CancellationToken stop)
    {
        if (release is not { } there || Version(there) is var version && (!channel.Carries(version) || !Versions.IsNewer(version, current))) return null;
        if (ForWindows(there) is not { } manifest) return null;
        var assets = Assets(there);
        var said = await Fetch(manifest, stop) ?? throw new UpdateException(L.Text("发布里的更新清单不完整"));
        // Before a word of it is read.
        if (!assets.TryGetValue(Signature, out var signature) || await Fetch(signature, stop) is not { } signed || !keys.Signed(said, signed))
            throw new UpdateException(L.Text("新版本没有 Janus 的签名，或者签名不对，没有更新"));
        return Release(version, Parse(said), assets, there["body"].Str, Uri.TryCreate(there["html_url"].Str, UriKind.Absolute, out var page) ? page : null);
    }

    /// <summary>The release its manifest describes. One that does not say all of it, or says it of another version, is not taken.</summary>
    internal static UpdateRelease Release(string version, Json manifest, Dictionary<string, Uri> assets, string notes, Uri? page)
    {
        UpdateFile? full = null, difference = null;
        foreach (var file in manifest["Assets"].Array)
        {
            var name = file["FileName"].Str;
            // The name is where it is put: nothing but a name.
            if (file["PackageId"].Str != "Janus" || file["Version"].Str != Versions.OfPackage(version) || !Package().IsMatch(name) || !Sum().IsMatch(file["SHA256"].Str)
                || file["Size"].Double is not > 0 || !assets.TryGetValue(name, out var url)) throw new UpdateException(L.Text("发布里的更新清单不完整"));
            var one = new UpdateFile(name, file["SHA256"].Str, (long)file["Size"].Double!.Value, url, file["From"].String);
            if (file["Type"].Str == "Full") full = one;
            else if (file["Type"].Str == "Delta" && one.From is not null) difference = one;
        }
        return new(version, full ?? throw new UpdateException(L.Text("发布里的更新清单不完整")), difference, notes, page);
    }

    [GeneratedRegex(@"^Janus-[0-9A-Za-z.\-]+\.nupkg\z")]
    private static partial Regex Package();

    [GeneratedRegex(@"^[0-9A-Fa-f]{64}\z")]
    private static partial Regex Sum();

    private Task<Json?> Get(string path, CancellationToken stop) => Read(new($"{api.AbsoluteUri.TrimEnd('/')}/{path}"), stop);

    private async Task<Json?> Read(Uri url, CancellationToken stop) => await Fetch(url, stop) is { } said ? Parse(said) : null;

    private static Json Parse(byte[] said)
    {
        try { return Json.Parse(said); }
        catch (System.Text.Json.JsonException) { throw new UpdateException(L.Text("GitHub 的回答读不懂")); }
    }

    /// <summary>What is at <paramref name="url"/>; null when there is nothing.</summary>
    private async Task<byte[]?> Fetch(Uri url, CancellationToken stop)
    {
        using var limit = CancellationTokenSource.CreateLinkedTokenSource(stop);
        limit.CancelAfter(TimeSpan.FromSeconds(30));
        try
        {
            using var request = new HttpRequestMessage(HttpMethod.Get, url);
            // GitHub refuses a request without a name.
            request.Headers.UserAgent.ParseAdd("Janus");
            using var answer = await http.SendAsync(request, limit.Token);
            if (answer.StatusCode == HttpStatusCode.NotFound) return null;
            if (answer.StatusCode != HttpStatusCode.OK) throw new UpdateException(L.Text($"GitHub 返回 {(int)answer.StatusCode}"));
            return await answer.Content.ReadAsByteArrayAsync(limit.Token);
        }
        catch (Exception e) when (e is HttpRequestException or IOException || e is OperationCanceledException && !stop.IsCancellationRequested)
        {
            throw new UpdateException(L.Text("连不上 GitHub"));
        }
    }
}
