namespace Janus.Base;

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

    /// <summary>The lines of one text, apart. Where its font lacks the characters another's stand in, which are taller than the lines are far from each other: each is then said to
    /// reach into the next, and there would be no place to cut between them. A line ends where the next begins.</summary>
    public static List<(double Top, double Bottom)> Apart(IReadOnlyList<(double Top, double Bottom)> lines) =>
        [.. lines.Select((l, i) => i + 1 < lines.Count ? (l.Top, Math.Min(l.Bottom, lines[i + 1].Top)) : l)];

    /// <summary>The next of what is read a page at a time: where it begins and how tall it is, whole lines both ways.</summary>
    /// <param name="top">Where the page before it begins.</param>
    /// <param name="seen">Where that one ends.</param>
    /// <param name="end">Where all of it ends. The last page is as full as the others.</param>
    /// <param name="room">How tall a page may be.</param>
    public static (double From, double Height) Next(IReadOnlyList<(double Top, double Bottom)> lines, double top, double seen, double end, double room)
    {
        var from = lines.Where(l => l.Bottom > seen + Slack).Select(l => l.Top).DefaultIfEmpty(seen).Min();
        // One taller than a page goes on where it was left.
        if (from <= top + Slack) from = seen;
        if (end - from <= room)
        {
            from = lines.Select(l => l.Top).Where(at => at < from && end - at <= room && !lines.Any(l => l.Top < at - Slack && l.Bottom > at + Slack)).DefaultIfEmpty(from).Min();
            return (from, end - from);
        }
        var cut = Cut([.. lines.Where(l => l.Bottom > from + Slack).Select(l => (l.Top - from, l.Bottom - from))], room);
        return (from, cut > 0 ? cut : room);
    }

    /// <summary>What the first <paramref name="count"/> lines take, all of them where there are fewer.</summary>
    public static double Of(IReadOnlyList<(double Top, double Bottom)> lines, int count) => lines.Take(count).Select(l => l.Bottom).DefaultIfEmpty().Max();
}
