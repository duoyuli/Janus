using Janus.Base;

namespace Janus.State;

/// <summary>How the person keeps the sidebar on this computer: open or not, grouped by project or by state, which groups are folded.</summary>
public sealed class SidebarModel(Defaults defaults) : Observable
{
    public enum By { Project, State }

    public bool Open
    {
        get;
        set { if (Set(ref field, value)) defaults.Set("janus.sidebarClosed", !value); }
    } = !defaults.Bool("janus.sidebarClosed");

    public By Grouping
    {
        get;
        set { if (Set(ref field, value)) defaults.Set("janus.sidebarGrouping", value == By.State ? "state" : "project"); }
    } = defaults.String("janus.sidebarGrouping") == "state" ? By.State : By.Project;

    public Many<string> Folded { get; private set => Set(ref field, value); } = [.. defaults.Strings("janus.sidebarFolded")];

    /// <summary>The chats whose handed-out work is listed: folded until the person opens it.</summary>
    public Many<string> Unfolded { get; private set => Set(ref field, value); } = [.. defaults.Strings("janus.sidebarUnfolded")];

    /// <summary>List what chat <paramref name="id"/> handed out, or fold it.</summary>
    public void Unfold(string id)
    {
        Unfolded = Turned(Unfolded, id);
        defaults.Set("janus.sidebarUnfolded", Json.List(Unfolded.Select(f => (Json)f)));
    }

    /// <summary><paramref name="had"/> without <paramref name="id"/>, or with it when it was not there.</summary>
    internal static Many<string> Turned(Many<string> had, string id) => had.Contains(id) ? [.. had.Where(f => f != id)] : [.. had.Append(id).Order(StringComparer.Ordinal)];

    /// <summary>Fold group <paramref name="id"/>, or unfold it.</summary>
    public void Fold(string id)
    {
        Folded = Turned(Folded, id);
        defaults.Set("janus.sidebarFolded", Json.List(Folded.Select(f => (Json)f)));
    }
}
