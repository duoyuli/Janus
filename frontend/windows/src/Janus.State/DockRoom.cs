namespace Janus.State;

/// <summary>How tall what waits over a composer may be, and the request in it: in a small window the conversation gives way until the request's answers are seen, and what the request says scrolls.</summary>
/// <param name="Dock">All of it, which scrolls beyond that; without an end where there is no room for that beside the composer, which then scrolls with it.</param>
/// <param name="Card">The request.</param>
public readonly record struct DockRoom(double Dock, double Card)
{
    /// <summary>What the conversation keeps while there is room.</summary>
    private const double Kept = 310;
    /// <summary>The composer, and a line of the conversation.</summary>
    private const double Composer = 150;
    private const double Least = 80;

    /// <param name="room">How tall the conversation is with its composer.</param>
    /// <param name="card">What the request needs for its answers and a few lines of what it says.</param>
    /// <param name="others">What else waits there.</param>
    public static DockRoom Of(double room, double card, double others)
    {
        // What scrolls within what scrolls would be a slit.
        if (room - Composer < Least) return new(double.PositiveInfinity, card);
        var dock = Math.Max(Least, Math.Max(room - Kept, Math.Min(card + others, room - Composer)));
        return new(dock, Math.Max(card, dock - others));
    }
}
