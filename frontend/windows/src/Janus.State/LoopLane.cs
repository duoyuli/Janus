using Janus.Base;
using Janus.Wire;

namespace Janus.State;

/// <summary>What stands on a Loop's day as time goes on: twelve hours back and twelve ahead of now, each at its place from 0 to 1. What the server said stays where it is
/// in time while the present moves.</summary>
public static class LoopLane
{
    /// <summary>How far it reaches each way (ms), as the server's `day` does.</summary>
    private const double Half = 12 * 60 * 60 * 1000;

    /// <summary>A time it looked, or (null) one it will.</summary>
    public readonly record struct Mark(double At, WakeState? State);

    private static double Place(double at, double now) => (at - now) / (Half * 2) + 0.5;

    /// <summary>In the order they are drawn: where two are at nearly the same time, the one that came to more is over the other.</summary>
    public static Many<Mark> Marks(LoopDay day, double now) =>
    [
        // One whose time went by is a wake by now: the next read has it.
        .. day.Ahead.Where(at => at > now && at < now + Half).Select(at => new Mark(Place(at, now), null)),
        .. day.Past.Where(w => w.At > now - Half).OrderBy(w => Over(w.State)).Select(w => new Mark(Place(w.At, now), w.State)),
    ];

    private static int Over(WakeState state) => state switch { WakeState.Quiet => 0, WakeState.Awake => 1, WakeState.Failed => 2, _ => 3 };

    /// <summary>The hours under it. One at the very end has no room.</summary>
    public static Many<(double At, string Text)> Hours(LoopDay day, double now) => [.. day.Marks.Select(m => (Place(m.At, now), m.Text)).Where(m => m.Item1 is > 0.02 and < 0.98)];
}
