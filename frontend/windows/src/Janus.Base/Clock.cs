namespace Janus.Base;

public static class Clock
{
    /// <summary>The minutes offered for a time of day: every five, and the one already chosen.</summary>
    public static Many<int> Minutes(int keeping) => [.. Enumerable.Range(0, 12).Select(n => n * 5).Append(keeping).Distinct().Order()];
}
