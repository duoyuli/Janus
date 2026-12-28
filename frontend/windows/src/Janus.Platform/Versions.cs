using System.Globalization;
using System.Text.RegularExpressions;
using Janus.Base;

namespace Janus.Platform;

/// <summary>Which releases this computer follows, and nothing but those. Stable: the date releases from main. RC: the candidates tagged on test
/// branches. Only the person crosses over, by changing it, and that never goes back to an older version: an older service refuses data a newer
/// one has upgraded.</summary>
public enum Channel { Stable, Rc }

/// <summary>Janus's version numbers: `2026.12.07.3`, and `2026.12.07.3-rc.1` for a candidate of it.</summary>
public static partial class Versions
{
    public static bool IsCandidate(string version) => version.Contains('-', StringComparison.Ordinal);

    /// <summary>Whether <paramref name="version"/> is one of this channel's.</summary>
    public static bool Carries(this Channel channel, string version) => IsCandidate(version) == (channel == Channel.Rc);

    public static string Title(this Channel channel) => channel == Channel.Stable ? L.Text("稳定版") : L.Text("测试版（RC）");

    /// <summary>A version as the app writes it: a candidate says it is one.</summary>
    public static string Label(string version) => IsCandidate(version) ? L.Text($"{version} 测试版") : version;

    /// <summary>Number by number, missing ones as 0. A candidate comes before its version.</summary>
    public static bool IsNewer(string a, string than)
    {
        var ((ofA, candidateA), (ofB, candidateB)) = (Split(a), Split(than));
        if (Compare(ofA, ofB) is var order and not 0) return order > 0;
        return (candidateA, candidateB) switch
        {
            (null, null) => false,
            (null, _) => true,
            (_, null) => false,
            var (x, y) => Compare(x, y) > 0,
        };
    }

    /// <summary>The version in the form of the installer's packages, three numbers without leading zeros: `package_version` in scripts/package.py is the
    /// same. Null for what is no release of Janus.</summary>
    public static string? OfPackage(string version)
    {
        if (Release().Match(version) is not { Success: true } m) return null;
        var day = (Number(m.Groups[2].Value) * 100 + Number(m.Groups[3].Value)).ToString(CultureInfo.InvariantCulture);
        return $"{m.Groups[1].Value}.{day}.{(m.Groups[4].Success ? Number(m.Groups[4].Value) : 0).ToString(CultureInfo.InvariantCulture)}{m.Groups[5].Value}";
    }

    [GeneratedRegex(@"^([0-9]{4})\.([0-9]{2})\.([0-9]{2})(?:\.([0-9]{1,6}))?(-rc\.[0-9]{1,6})?\z")]
    private static partial Regex Release();

    private static (int[] Numbers, int[]? Candidate) Split(string version)
    {
        var dash = version.IndexOf('-', StringComparison.Ordinal);
        return dash < 0 ? (Numbers(version), null) : (Numbers(version[..dash]), Numbers(version[(dash + 1)..].TrimStart([.. "abcdefghijklmnopqrstuvwxyz."])));
    }

    private static int[] Numbers(string dotted) => [.. dotted.Split('.').Select(Number)];
    private static int Number(string digits) => int.TryParse(digits, NumberStyles.None, CultureInfo.InvariantCulture, out var n) ? n : 0;

    private static int Compare(int[] a, int[] b)
    {
        for (var i = 0; i < Math.Max(a.Length, b.Length); i++)
            if (a.ElementAtOrDefault(i).CompareTo(b.ElementAtOrDefault(i)) is var order and not 0) return order;
        return 0;
    }
}
