using Janus.Base;
using Janus.Wire;

namespace Janus.State;

/// <summary>How the person keeps the sidebar on this computer: open or not, grouped by project or by state, which groups are folded.</summary>
public sealed class SidebarModel(Defaults defaults, Api api) : Observable, IStreamListener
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

    private readonly Dictionary<string, RecordPager> whole = [];

    /// <summary>All that chat <paramref name="id"/> handed out, as far as it is read; null until the person asks for it (`ShowAll`).</summary>
    public RecordPager? Whole(string id) => whole.GetValueOrDefault(id);

    /// <summary>What to list of the work chat <paramref name="id"/> handed out: everything once that is read, else what the server <paramref name="listed"/> of it.</summary>
    public Many<RecordRow> Shown(string id, Many<RecordRow> listed) => Whole(id) is { Loaded: true } all ? all.Records : listed;

    /// <summary>List all that chat <paramref name="id"/> handed out.</summary>
    public async Task ShowAll(string id)
    {
        if (whole.ContainsKey(id)) return;
        var pager = whole[id] = new(api, "/api/records?chat=" + Api.Q(id));
        pager.Changed += _ => Tell(nameof(Whole));
        await pager.Refresh();
    }

    public async Task ListsRead()
    {
        foreach (var (id, pager) in whole.ToArray())
        {
            await pager.Refresh();
            // The chat is gone, or all it handed out is.
            if (pager is { Loaded: true, Records.Count: 0 } && Whole(id) == pager) whole.Remove(id);
        }
    }

    /// <summary>List what chat <paramref name="id"/> handed out, the latest to start with, or fold it.</summary>
    public void Unfold(string id)
    {
        whole.Remove(id);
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
