using Janus.Wire;

namespace Janus.State;

/// <summary>Where things stand on a task's timeline drawn <paramref name="width"/> wide.</summary>
public sealed class Lanes(Timeline line, double width)
{
    /// <summary>A word over the lanes, as wide as its figures.</summary>
    public sealed record Label(string Text, double X, double Width);

    /// <summary>How a stretch is drawn: its place among its track's segments, and whether the lead handed it out just then.</summary>
    public sealed record Block(int Index, Timeline.Segment Of, bool HandedOut);

    public double X(double at)
    {
        var whole = Length(line.To);
        return whole > 0 ? Math.Clamp(Length(at) / whole, 0, 1) * width : 0;
    }

    /// <summary>Where a stretch that began at <paramref name="at"/> is drawn: one that began just before the end keeps <paramref name="least"/> to be seen in.</summary>
    public double Begin(double at, double least) => Math.Max(0, Math.Min(X(at), width - least));

    /// <summary>The present, which waits at the end of what was read for the next read; null once time no longer goes on.</summary>
    public double? Present(double now) => line.Live ? X(Math.Clamp(now, line.From, line.To)) : null;

    /// <summary>The time from the start to <paramref name="at"/> as drawn: of a gap, only what it shows.</summary>
    private double Length(double at) => line.Gaps.Where(g => at > g.From && g.To > g.From)
        .Aggregate(at - line.From, (sum, g) => sum - (Math.Min(at, g.To) - g.From) * (1 - g.Shown / (g.To - g.From)));

    /// <summary>The time over the lanes: how long each gap was where that fits in it, and each tick that touches nothing already there.</summary>
    public IReadOnlyList<Label> Labels()
    {
        // The first and the last stay whole at the edges.
        Label Put(string text, double x)
        {
            var wide = text.Sum(c => c < 128 ? 7.2 : 12) + 2;
            return new(text, Math.Min(Math.Max(x - wide / 2, 0), width - wide), wide);
        }
        var placed = new List<Label>();
        foreach (var gap in line.Gaps)
        {
            double from = X(gap.From), to = X(gap.To);
            if (Put(gap.Label, (from + to) / 2) is var said && said.Width <= to - from) placed.Add(said);
        }
        foreach (var tick in line.Ticks)
        {
            var next = Put(tick.Label, X(tick.At));
            if (placed.All(p => next.X >= p.X + p.Width + 6 || next.X + next.Width + 6 <= p.X)) placed.Add(next);
        }
        return placed;
    }

    /// <summary>The stretches of <paramref name="track"/>. One is handed out where a try begins, not where its work goes on after a wait.</summary>
    public static IReadOnlyList<Block> Blocks(Timeline.Track track)
    {
        var begun = new HashSet<(string, int)>();
        return [.. track.Segments.Select((s, i) => new Block(i, s, s is { Subtask: { } id, Attempt: { } n } && begun.Add((id, n))))];
    }

    /// <summary>The newest stretch of <paramref name="subtask"/>, by whose track it is on and its place there.</summary>
    public static (string Member, int Index)? Newest(Timeline line, string subtask)
    {
        foreach (var track in line.Tracks)
            for (var i = track.Segments.Count - 1; i >= 0; i--)
                if (track.Segments[i].Subtask == subtask) return (track.Member, i);
        return null;
    }
}
