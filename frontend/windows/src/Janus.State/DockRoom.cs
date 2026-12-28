namespace Janus.State;

/// <summary>How tall what waits over a composer may be, and the request in it: in a small window the conversation gives way until the request's first lines and its answers are seen, and what else it says scrolls.</summary>
/// <param name="Dock">All of it, which scrolls beyond that; without an end where there is no room for the request beside the composer, which then scrolls with it: the request goes first.</param>
/// <param name="Card">The request.</param>
public readonly record struct DockRoom(double Dock, double Card)
{
    /// <summary>What the conversation keeps while there is room.</summary>
    private const double Kept = 310;
    /// <summary>The composer, and a line of the conversation.</summary>
    private const double Composer = 150;
    /// <summary>What is round it over the composer.</summary>
    private const double Around = 14;
    private const double Least = 80;

    /// <param name="room">How tall the conversation is with its composer.</param>
    /// <param name="card">What the request needs for its answers and the first lines of what it says.</param>
    /// <param name="others">What else waits there.</param>
    public static DockRoom Of(double room, double card, double others)
    {
        // What scrolls within what scrolls would be a slit. The request is no taller than what is seen, so that its answers are.
        if (room - Composer < Least || card > 0 && card + others > room - Composer)
            return new(double.PositiveInfinity, Math.Min(card, Math.Max(0, room - Around - (others < room / 2 ? others : 0))));
        var dock = Math.Max(Least, Math.Max(room - Kept, Math.Min(card + others, room - Composer)));
        return new(dock, Math.Max(card, dock - others));
    }
}
