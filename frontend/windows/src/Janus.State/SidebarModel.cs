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

    /// <summary>Fold group <paramref name="id"/>, or unfold it.</summary>
    public void Fold(string id)
    {
        Folded = Folded.Contains(id) ? [.. Folded.Where(f => f != id)] : [.. Folded.Append(id).Order(StringComparer.Ordinal)];
        defaults.Set("janus.sidebarFolded", Json.List(Folded.Select(f => (Json)f)));
    }
}
