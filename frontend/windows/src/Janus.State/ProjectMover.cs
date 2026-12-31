using Janus.Base;

namespace Janus.State;

/// <summary>A project on its way to another place, in the list's room, whose top left is 0. Every project shows as its name alone meanwhile, in a list that closed up round the one dragged: that one stays
/// under the pointer, whatever stood open over it.</summary>
public sealed class ProjectDrag : Observable
{
    /// <summary>How high a name is, the room over it, and both.</summary>
    public const double Name = 34, Gap = 6, Row = Name + Gap;
    /// <summary>How far the pointer goes before it drags.</summary>
    public const double Threshold = 4;
    /// <summary>How near the edge of the room the list moves on.</summary>
    private const double Edge = 28;

    private readonly double height;
    private readonly Func<IReadOnlyList<string>> order;

    /// <summary>Pressed on the name of <paramref name="id"/>, which starts at <paramref name="from"/>, in a room <paramref name="height"/> high. <paramref name="order"/> is the list as it is now, which may
    /// change while the person drags.</summary>
    public ProjectDrag(string id, double from, (double X, double Y) at, double height, Func<IReadOnlyList<string>> order)
    {
        (Id, At, this.height, this.order) = (id, at, height, order);
        Top = from - Gap - Math.Max(0, Where()) * Row;
    }

    public string Id { get; }
    /// <summary>The pointer.</summary>
    public (double X, double Y) At { get; private set => Set(ref field, value); }
    /// <summary>Where the first name's row is.</summary>
    public double Top { get; private set => Set(ref field, value); }

    private int Where() => order().ToList().IndexOf(Id);

    /// <summary>Between which two of the others it lands: the first whose middle is below the pointer comes after it.</summary>
    public int Lands
    {
        get
        {
            var own = Where();
            return Enumerable.Range(0, order().Count).Count(i => i != own && Top + i * Row + Gap + Name / 2 <= At.Y);
        }
    }

    /// <summary>Where the line is drawn: under the name it lands after, over all of them at the top.</summary>
    public double Line
    {
        get
        {
            var (own, lands) = (Where(), Lands);
            // The one dragged keeps its place in the list.
            var after = lands == 0 ? 0 : own >= 0 && own < lands ? lands + 1 : lands;
            return Top + after * Row + Gap / 2;
        }
    }

    public void MoveTo(double x, double y) => At = (x, y);

    /// <summary>One step of the list while the pointer is at the edge of the room, faster the nearer it is, not past the list's end. Whether it moved.</summary>
    public bool Scroll()
    {
        // With room for the line under the last one.
        var end = Top + order().Count * Row + Gap;
        var step = At.Y < Edge ? Math.Min(Speed(Edge - At.Y), Math.Max(0, -Top)) : At.Y > height - Edge ? -Math.Min(Speed(At.Y - height + Edge), Math.Max(0, end - height)) : 0;
        Top += step;
        return step != 0;
    }

    private static double Speed(double into) => 2 + Math.Min(into, Edge * 2) / 5;
}

/// <summary>The person puts the projects in another order: by dragging one, one place at a time, and back.</summary>
public sealed class ProjectMover : Observable
{
    private readonly AppStore root;
    private readonly SidebarModel side;
    private readonly Stack<(string Id, ProjectSpot To)> undo = [], redo = [];

    public ProjectMover(AppStore root, SidebarModel side)
    {
        (this.root, this.side) = (root, side);
        root.Changed += what => { if (what == nameof(AppStore.Sidebar) && Drag is { } drag && !Ids.Contains(drag.Id)) Drop(); };
        side.Changed += what => { if (what == nameof(SidebarModel.Grouping)) Drop(); };
    }

    private IReadOnlyList<string> Ids => root.Sidebar.ProjectIds;

    public ProjectDrag? Drag { get; private set => Set(ref field, value); }

    /// <summary>What was just moved, for the list to bring into view, and that in words for a screen reader; a new one each time.</summary>
    public sealed record Move(string Id, string Said);
    public Move? Last { get; private set { field = value; Tell(); } }

    /// <summary>The person drags project <paramref name="id"/>, by its name at <paramref name="from"/>. By state there is no order of projects to see it move in.</summary>
    public bool Begin(string id, double from, (double X, double Y) at, double height)
    {
        if (side.Grouping != SidebarModel.By.Project || Ids.Count < 2 || !Ids.Contains(id)) return false;
        Drag = new(id, from, at, height, () => Ids);
        return true;
    }

    /// <summary>The pointer let go: the project goes where the line is.</summary>
    public void LetGo()
    {
        if (Drag is not { } drag) return;
        var lands = drag.Lands;
        Drop();
        Put(drag.Id, ProjectSpot.At(lands, [.. Ids.Where(i => i != drag.Id)]), undo, anew: true);
    }

    /// <summary>Everything is where it was.</summary>
    public void Drop() => Drag = null;

    /// <summary>Move project <paramref name="id"/> one place up (-1) or down (1), if there is one.</summary>
    public void By(string id, int step)
    {
        if (MayMove(id, step)) Put(id, ProjectSpot.At(Ids.ToList().IndexOf(id) + step, [.. Ids.Where(i => i != id)]), undo, anew: true);
    }

    public bool MayMove(string id, int step) => side.Grouping == SidebarModel.By.Project && Ids.ToList().IndexOf(id) is >= 0 and var at && at + step >= 0 && at + step < Ids.Count;

    public bool MayUndo => undo.Count > 0;
    public bool MayRedo => redo.Count > 0;

    /// <summary>Put the project moved last back between those it was between.</summary>
    public void Undo() { if (undo.TryPop(out var last)) Put(last.Id, last.To, redo, anew: false); }

    public void Redo() { if (redo.TryPop(out var last)) Put(last.Id, last.To, undo, anew: false); }

    /// <param name="back">Where the way back from this is kept.</param>
    /// <param name="anew">The person's own move, after which there is nothing to do again.</param>
    private void Put(string id, ProjectSpot spot, Stack<(string, ProjectSpot)> back, bool anew)
    {
        var ids = Ids;
        if (spot.Moving(id, ids) is not { } after)
        {
            root.Show(ids.Contains(id) ? L.Text("原来旁边的项目已经不在了，没有移动") : L.Text("这个项目已经不在了"));
            return;
        }
        if (after.SequenceEqual(ids)) return;
        back.Push((id, ProjectSpot.At(ids.ToList().IndexOf(id), [.. ids.Where(i => i != id)])));
        if (anew) redo.Clear();
        _ = root.Place(id, spot);
        var name = root.Sidebar.Projects.First(p => p.Id == id).Name;
        Last = new(id, L.Text($"「{name}」移到了第 {after.ToList().IndexOf(id) + 1} 个，共 {after.Count} 个"));
    }
}
