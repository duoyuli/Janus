using System.Text.RegularExpressions;

namespace Janus.Base;

/// <summary>How values are written, as the Mac app writes them (`JanusBase/Format.swift`).</summary>
public static partial class Format
{
    /// <summary>How long <paramref name="ms"/> is.</summary>
    public static string Dur(double ms)
    {
        var s = Math.Max(0, (int)Math.Round(ms / 1000, MidpointRounding.AwayFromZero));
        if (ms < 1000) return L.Text("不到 1 秒");
        if (s < 60) return L.Text($"{s} 秒");
        if (s < 3600) return L.Text($"{s / 60} 分 {(s % 60).ToString("00", System.Globalization.CultureInfo.InvariantCulture)} 秒");
        return L.Text($"{s / 3600} 小时 {s % 3600 / 60} 分");
    }

    /// <summary>A download's size: 「12.3 MB」.</summary>
    public static string Bytes(long n) => n switch
    {
        < 1000 => $"{n.ToString(L.Culture)} B",
        < 1_000_000 => $"{(n / 1e3).ToString("0", L.Culture)} KB",
        < 1_000_000_000 => $"{(n / 1e6).ToString("0.0", L.Culture)} MB",
        _ => $"{(n / 1e9).ToString("0.00", L.Culture)} GB",
    };

    /// <summary>The time of day of <paramref name="at"/>, milliseconds since 1970.</summary>
    public static string Clock(double at) => Local(at).ToString("HH:mm:ss", System.Globalization.CultureInfo.InvariantCulture);

    /// <summary>A path as people write it on Windows: whole, with `\`. One that is of a folder already known (`src/a.md`) stays as it is.</summary>
    /// <param name="home">The person's own folder, which `~` stands for; the one of this account when not given.</param>
    public static string Path(string path, string? home = null)
    {
        if (path == "~" || path.StartsWith("~/", StringComparison.Ordinal) || path.StartsWith(@"~\", StringComparison.Ordinal))
            path = (home ?? Environment.GetFolderPath(Environment.SpecialFolder.UserProfile)) + path[1..];
        return Drive().IsMatch(path) ? path.Replace('/', '\\') : path;
    }

    /// <summary>`Path`, for the start page until it calls that itself.</summary>
    public static string Tilde(string path) => Path(path);

    [GeneratedRegex(@"^[A-Za-z]:[\\/]")]
    private static partial Regex Drive();
}
