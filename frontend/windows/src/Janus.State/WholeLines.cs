namespace Janus.State;

/// <summary>Where words that do not all fit are cut: under a line, never through one. Each line is where it stands, from its top to its bottom.</summary>
public static class WholeLines
{
    /// <summary>Less than this of a line is a rounding.</summary>
    private const double Slack = 1;

    /// <summary>How much of <paramref name="room"/> shows only whole lines; nothing where not even the first fits.</summary>
    public static double Cut(IReadOnlyList<(double Top, double Bottom)> lines, double room)
    {
        var cut = 0.0;
        foreach (var (_, bottom) in lines)
            if (bottom > cut && bottom <= room && !lines.Any(l => l.Top < bottom - Slack && l.Bottom > bottom + Slack)) cut = bottom;
        return cut;
    }

    /// <summary>What the first <paramref name="count"/> lines take, all of them where there are fewer.</summary>
    public static double Of(IReadOnlyList<(double Top, double Bottom)> lines, int count) => lines.Take(count).Select(l => l.Bottom).DefaultIfEmpty().Max();
}
