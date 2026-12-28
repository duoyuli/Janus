namespace Janus.Base;

/// <summary>Moments, in milliseconds since 1970 as the server sends them.</summary>
public static partial class Format
{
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

    /// <summary>A day and time in this computer's zone: 「今天 09:00」, 「3月2日 09:00」, with the year when it is another.</summary>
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

    /// <summary>Tomorrow at <paramref name="hour"/>, in this computer's zone.</summary>
    public static DateTimeOffset TomorrowAt(int hour) => new(DateTime.Today.AddDays(1).AddHours(hour));

    private static DateTimeOffset Local(double ms) => DateTimeOffset.FromUnixTimeMilliseconds((long)ms).ToLocalTime();
}
