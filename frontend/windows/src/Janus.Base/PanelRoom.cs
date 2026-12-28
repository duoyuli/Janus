namespace Janus.Base;

/// <summary>The room a panel has beside a conversation (the Mac app's `PanelRoom`).</summary>
public static class PanelRoom
{
    /// <summary>With less room than this, the panel goes over the conversation.</summary>
    public const double Least = 820;
    /// <summary>The panel is never narrower than this beside the conversation.</summary>
    private const double Slimmest = 412;
    /// <summary>What the conversation keeps when the panel is made wider for its tabs.</summary>
    private const double Conversation = 480;
    /// <summary>The longest lines of what a panel shows as text, however wide it is made.</summary>
    public const double Text = 880;

    /// <summary>Whether the panel of a page <paramref name="page"/> wide lies over the conversation.</summary>
    public static bool Narrow(double page) => page < Least;

    /// <summary>How wide the panel is while it does not take the page. <paramref name="fits"/> is what its own tabs need, longer in some languages.</summary>
    public static double Side(double page, double fits = 0) =>
        Narrow(page) ? Math.Min(Math.Max(480, fits), page) : Math.Max(Math.Clamp(page * 0.44, Slimmest, 520), Math.Min(fits, page - Conversation));
}
