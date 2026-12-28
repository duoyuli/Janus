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

    /// <summary>A path with the person's own folder as `~`.</summary>
    public static string Tilde(string path) => Home().Replace(path, "~$1");

    [GeneratedRegex(@"^(?:[A-Za-z]:\\Users|/Users|/home)[\\/][^\\/]+([\\/]|$)")]
    private static partial Regex Home();
}
