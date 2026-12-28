namespace Janus.Base;

/// <summary>Moments, in milliseconds since 1970 as the server sends them.</summary>
public static partial class Format
{
    /// <summary>The zone every time the app writes is in: the one Janus keeps time in, as the server's times are. One for the process, as the Mac app's
    /// `NSTimeZone.default` is.</summary>
    public static TimeZoneInfo Zone { get; private set; } = TimeZoneInfo.Local;

    /// <summary>Write times in <paramref name="zone"/> from now on; whether that is another than before.</summary>
    public static bool KeepTimeIn(TimeZoneInfo zone)
    {
        var other = zone.Id != Zone.Id || !zone.HasSameRules(Zone);
        Zone = zone;
        return other;
    }

    public static double NowMs() => DateTimeOffset.UtcNow.ToUnixTimeMilliseconds();

    /// <summary>How long ago <paramref name="ms"/> was, and its day and time once that is a day or more.</summary>
    public static string Ago(double ms, double nowMs)
    {
        var s = Math.Max(0, (int)Math.Round((nowMs - ms) / 1000, MidpointRounding.AwayFromZero));
        return s switch
        {
            < 10 => L.Text("刚刚"),
            < 60 => L.Text($"{s} 秒前"),
            < 3600 => L.Text($"{s / 60} 分钟前"),
            < 86400 => L.Text($"{s / 3600} 小时前"),
            _ => When(ms, nowMs),
        };
    }

    /// <summary>A day and time: 「今天 09:00」, 「3月2日 09:00」, with the year when it is another.</summary>
    public static string When(double ms, double nowMs)
    {
        DateTimeOffset at = Local(ms), now = Local(nowMs);
        var time = at.ToString("HH:mm", L.Culture);
        return (at.Date - now.Date).Days switch
        {
            0 => L.Text($"今天 {time}"),
            -1 => L.Text($"昨天 {time}"),
            1 => L.Text($"明天 {time}"),
            _ => at.ToString(at.Year == now.Year ? L.Text("M月d日 HH:mm") : L.Text("yyyy年M月d日 HH:mm"), L.Culture),
        };
    }

    /// <summary>The day after <paramref name="nowMs"/>'s, at <paramref name="hour"/>.</summary>
    public static DateTimeOffset TomorrowAt(int hour, double nowMs)
    {
        var at = Local(nowMs).Date.AddDays(1).AddHours(hour);
        return new(at, Zone.GetUtcOffset(at));
    }

    private static DateTimeOffset Local(double ms) => TimeZoneInfo.ConvertTime(DateTimeOffset.FromUnixTimeMilliseconds((long)ms), Zone);
}
