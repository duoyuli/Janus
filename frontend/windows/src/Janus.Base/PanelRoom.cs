namespace Janus.Base;

/// <summary>The room a panel has beside a conversation (the Mac app's `PanelRoom`).</summary>
public static class PanelRoom
{
    /// <summary>With less room than this, the panel goes over the conversation.</summary>
    public const double Least = 820;
    /// <summary>With less than this beside the conversation, the seven tabs of the steward's do not all show.</summary>
    private const double Tabs = 412;
    /// <summary>The longest lines of what a panel shows as text, however wide it is made.</summary>
    public const double Text = 880;

    /// <summary>Whether the panel of a page <paramref name="page"/> wide lies over the conversation.</summary>
    public static bool Narrow(double page) => page < Least;

    /// <summary>How wide the panel is while it does not take the page.</summary>
    public static double Side(double page) => Narrow(page) ? Math.Min(480, page) : Math.Clamp(page * 0.44, Tabs, 520);
}
