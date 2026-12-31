using Janus.Base;
using Janus.Design;
using Janus.Overview;
using Janus.People;
using Janus.Platform;
using Janus.State;
using Janus.Wire;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Media;
using Windows.Foundation;

namespace Janus.Shell;

/// <summary>The left of the window: where to start something, what waits, the steward, then the projects with what was last done in each, as the server lays them out
/// (`GET /api/sidebar`).</summary>
internal sealed partial class Sidebar : View
{
    /// <summary>How far what is in a project is set in, one step under its name.</summary>
    private const double Inset = 12;
    /// <summary>Where the line comes down on which the work a chat handed out hangs, the middle of that chat's mark; and where the rows on it start.</summary>
    private const double Stem = 9 + Inset + 8, Hung = 40;

    /// <summary>Where a row stands: at the side's edge, in a project, or on the line under the chat that handed it out, which ends at the last.</summary>
    private enum Place { Edge, Inside, Under, UnderLast }

    private readonly AppStores stores;
    private readonly KeyedPanel entries = new(), list = new() { Padding = new(0, 0, 0, 10) }, foot = new();

    private readonly ScrollViewer scroll;
    /// <summary>Where the list is seen; a drag is measured from its top left.</summary>
    private readonly Grid room;

    private AppStore Store => stores.Root;
    private SidebarModel Model => stores.Sidebar;

    public Sidebar(AppStores stores)
    {
        this.stores = stores;
        var grid = new Grid { Padding = new(8, 4, 8, 8) };
        foreach (var height in new[] { GridLength.Auto, new(1, GridUnitType.Star), GridLength.Auto }) grid.RowDefinitions.Add(new() { Height = height });
        scroll = new() { Content = list, HorizontalScrollBarVisibility = ScrollBarVisibility.Disabled };
        room = new Grid { Background = Theme.Clear, Children = { scroll } };
        foreach (var (part, row) in new (FrameworkElement, int)[] { (entries, 0), (room, 1), (foot, 2) })
        {
            Grid.SetRow(part, row);
            grid.Children.Add(part);
        }
        Content = grid;
        Watch(Store, Draw, nameof(AppStore.Sidebar), nameof(AppStore.Setup), nameof(AppStore.Screen), nameof(AppStore.ShowingSettings), nameof(AppStore.Renaming), nameof(AppStore.ServiceLostAt));
        Watch(Store.Inbox, Draw, nameof(InboxModel.View));
        Watch(stores.Steward, Draw, nameof(StewardStore.Read));
        Watch(Store.Services.Updater, Draw, nameof(Updater.Status));
        // What the steward is called and how much waits there is said here before its page is opened.
        if (!stores.Steward.Read.Asked) _ = stores.Steward.Load();
        Watch(Model, Draw, nameof(SidebarModel.Grouping), nameof(SidebarModel.Folded), nameof(SidebarModel.Unfolded), nameof(SidebarModel.Whole));
        TakeDrags();
    }

    private Screen? On => Store.ShowingSettings ? null : Store.Screen;

    private void Draw()
    {
        var byProject = Model.Grouping == SidebarModel.By.Project;
        entries.Show([
            Row(new("start", L.Text("新建")) { On = On is Screen.Start(var place) && place == StartPlace.Anywhere, Mark = Icon.Plus }, new Screen.Start(StartPlace.Anywhere)),
            Row(new("inbox", L.Text("收件箱")) { On = On is Screen.Inbox, Mark = Icon.Inbox, Waiting = Store.Pending }, new Screen.Inbox()),
            Row(new("steward", stores.Steward.Name) { On = On is Screen.Steward, Mark = Icon.Steward, Waiting = stores.Steward.View?.Waiting ?? 0 }, new Screen.Steward()),
            new("head", byProject, () => Head(byProject ? L.Text("项目") : L.Text("按状态"), Parts.Line(0, Parts.Symbol(Icon.Filter, byProject ? L.Text("改为按状态分组") : L.Text("改为按项目分组"), () => Model.Grouping = byProject ? SidebarModel.By.State : SidebarModel.By.Project, Theme.Faint),
                Parts.Symbol(Icon.Plus, L.Text("新建项目"), () => Store.Show(new NewProjectSheet()), Theme.Faint)))),
        ]);
        list.Show(byProject ? ByProject() : ByState());
        var lost = Store.ServiceLostAt is not null;
        foot.Show([
            .. UpdateBadge.Of(Store) is { } update ? [update] : Array.Empty<Keyed>(),
            .. Store.ServerNotice is { } notice ? [new Keyed("notice", notice, () => new Border { Child = Parts.Text(notice, Face.Fine, Theme.You, wrap: true), Padding = new(8, 4, 8, 4) })] : Array.Empty<Keyed>(),
            .. Store.Sidebar.GetStarted is { } steps && !Store.OnFirstPage ? [new Keyed("get-started", steps, () => GetStartedList.Card(Store, steps))] : Array.Empty<Keyed>(),
            Row(new("settings", L.Text("设置")) { On = Store.ShowingSettings, Mark = Icon.Settings, Trail = lost ? L.Text("服务没有应答") : L.Text("服务已连接") }, Store.OpenSettings),
        ]);
    }

    private IEnumerable<Keyed> ByProject()
    {
        var side = Store.Sidebar;
        if (side.Projects.Count == 0 && side.Cloning.Count == 0)
            yield return new("none", null, () => new Border { Child = Parts.Text(L.Text("还没有项目。"), color: Theme.Faint), Padding = new(8, 4, 8, 4) });
        foreach (var clone in side.Cloning) yield return new("clone " + clone.Id, clone, () => Cloning(clone));
        foreach (var p in side.Projects)
        {
            var folded = Model.Folded.Contains(p.Id);
            var on = On is Screen.Project(var id) && id == p.Id || On is Screen.Start(var place) && place.ProjectId == p.Id || On is Screen.Memory(var of) && of == p.Id;
            yield return new("project " + p.Id, (p.Name, folded, on, folded ? p.Waiting : 0), () => ProjectHead(p, folded, on));
            if (folded) continue;
            if (p.Loops is { } loops)
                yield return Row(new("loops " + p.Id, L.Text("值班")) { On = On is Screen.Loops(var l) && l == p.Id, Mark = Icon.Clock, Waiting = loops.Waiting, Trail = loops.Line, Place = Place.Inside }, new Screen.Loops(p.Id));
            if (p.Records.Count == 0 && p.More == 0)
                yield return Row(new("empty " + p.Id, L.Text("还没有内容，从这里开始")) { Faint = true, Place = Place.Inside }, new Screen.Start(new(p.Id)));
            foreach (var r in p.Records)
            {
                yield return Record(r, Place.Inside);
                if (r.Under is not { } under || !Model.Unfolded.Contains(r.Id)) continue;
                foreach (var given in HandedOut(r.Id, under)) yield return given;
            }
        }
        yield return new("loose", null, () => Head(L.Text("临时对话"), Parts.Symbol(Icon.Plus, L.Text("新建临时对话"), () => Store.Open(new Screen.Start(StartPlace.InNone)), Theme.Faint)));
        foreach (var r in side.Loose) yield return Record(r);
    }

    /// <summary>The work chat <paramref name="chat"/> handed out, on a line that ends at the last of what is there: those the server lists, or every one once asked for.</summary>
    private IEnumerable<Keyed> HandedOut(string chat, UnderRecord under)
    {
        var (all, shown) = (Model.Whole(chat), Model.Shown(chat, under.Records));
        var goesOn = all?.Problem is null && (all is { Loaded: true } ? all.Next is not null : under.More > 0);
        for (var i = 0; i < shown.Count; i++) yield return Record(shown[i], goesOn || i < shown.Count - 1 ? Place.Under : Place.UnderLast);
        if (all?.Problem is { } problem)
            yield return new("unread under " + chat, problem, () => new Border { Child = ProblemView.Note(problem, Store, all.Retry), Margin = new(Hung, 6, 0, 6) });
        else if (all is { Loaded: true })
        {
            if (all.Next is { } next) yield return new("reading under " + chat, next, () => Stood(RecordsPart.More(all), Place.UnderLast));
        }
        else if (under.More > 0)
            yield return Row(new("more under " + chat, L.Text($"还有 {under.More} 件")) { Faint = true, Help = L.Text("在这里列出其余的"), Place = Place.UnderLast }, () => _ = Rest(chat, under.Records));
    }

    /// <summary>List the rest of what chat <paramref name="chat"/> handed out after those <paramref name="listed"/>: the first that comes has the keyboard, in the place of the row that was clicked.</summary>
    private async Task Rest(string chat, Many<RecordRow> listed)
    {
        await Model.ShowAll(chat);
        if (Model.Whole(chat) is not { Loaded: true } all || all.Records.FirstOrDefault(r => listed.All(l => l.Id != r.Id)) is not { } first) return;
        Draw();
        UpdateLayout();
        (list.Of("record " + first.Id) as FrameworkElement)?.Descendant<Button>(_ => true)?.Focus(FocusState.Programmatic);
    }

    private IEnumerable<Keyed> ByState()
    {
        foreach (var g in Store.Sidebar.ByState)
        {
            yield return new("state " + g.Id, g.Name, () => Head(g.Name));
            foreach (var r in g.Records) yield return Record(r);
        }
    }

    /// <param name="place">Under the chat that handed it out, that one brings its copy back: that the copy holds something is no news.</param>
    private Keyed Record(RecordRow r, Place place = Place.Edge)
    {
        var help = string.Join('\n', new[] { r.InCopy?.Hint ?? r.Title, place == Place.Edge ? r.ProjectName ?? "" : "", string.Join(L.Text("、"), r.People.Select(p => p.Name)), r.Label.Text }.Where(s => s.Length > 0));
        if (Store.Renaming == (r.Id, AppStore.ListPlace.Sidebar))
            return new("record " + r.Id, ("renamed", place), () => Stood(new Border { Child = RecordLine.Rename(Store, r), Padding = new(place == Place.Inside ? Inset : 0, 0, 0, 0) }, place));
        // Only in its project: in the other lists what it handed out stays folded.
        var under = place == Place.Inside ? r.Under : null;
        var open = under is not null && Model.Unfolded.Contains(r.Id);
        var (end, waits) = r.End(folded: !open);
        // Folded, its row says what waits in there, and stands for a page of it: else no row would be lit.
        var folded = open ? null : r.Under;
        var row = Row(new("record " + r.Id, r.Title)
        {
            On = On is Screen.Record(var id, _) && (id == r.Id || folded?.Records.Any(u => u.Id == id) == true), People = r.People, Lit = r.AtWork || waits, Trail = end, TrailWaits = waits,
            InCopy = place is Place.Under or Place.UnderLast ? null : r.InCopy?.Files, Help = help, Place = place, Gave = under is null ? null : (under.Records.Count + under.More, open),
        }, () => Store.Open(new Screen.Record(r.Id, r.Owner)), () => Model.Unfold(r.Id));
        // What its menu does goes by more than the row shows.
        return row with { Content = (row.Content, r), Make = () => Menus.On(row.Make(), () => RecordLine.Menu(Store, r, AppStore.ListPlace.Sidebar)) };
    }

    /// <summary>How many things the chat called <paramref name="title"/> handed out: a click lists them under it, or folds them.</summary>
    private static Button Gave(string title, int count, bool open, Action click)
    {
        var label = open ? L.Text("收起派出的活") : L.Text("展开派出的活");
        var line = Parts.Line(4, Parts.Text(L.Text($"{count} 件"), Face.Fine, Theme.Dim), Parts.Symbol(open ? Icon.ChevronDown : Icon.ChevronRight, 8, Theme.Dim));
        (line.Padding, line.MinHeight) = (new(7, 0, 6, 0), 20);
        var tag = Parts.Bare(line, L.Text($"{label}「{title}」"), click);
        (tag.CornerRadius, tag.VerticalAlignment) = (Radius.Chip, VerticalAlignment.Center);
        Parts.Paint(tag, Theme.Up2, Theme.Picked, Theme.Pressed, Theme.Ink, Theme.Clear);
        ToolTipService.SetToolTip(tag, label);
        return KeyedPanel.Renamed(tag, "fold");
    }

    /// <summary><paramref name="row"/> where it stands; under a chat with its piece of the line it hangs on.</summary>
    private static FrameworkElement Stood(FrameworkElement row, Place place)
    {
        if (place is not (Place.Under or Place.UnderLast)) return row;
        row.Margin = new(Hung, 0, 0, 0);
        var hung = new Grid { RowDefinitions = { new(), new() } };
        var down = new Border { Width = 1, Background = Theme.Line2, HorizontalAlignment = HorizontalAlignment.Left, Margin = new(Stem, 0, 0, 0) };
        var across = new Border { Height = 1, Width = Hung - Stem - 3, Background = Theme.Line2, HorizontalAlignment = HorizontalAlignment.Left, VerticalAlignment = VerticalAlignment.Bottom, Margin = new(Stem + 1, 0, 0, 0) };
        if (place == Place.Under) Grid.SetRowSpan(down, 2);
        Grid.SetRowSpan(row, 2);
        foreach (var part in new FrameworkElement[] { down, across, row }) hung.Children.Add(part);
        return hung;
    }

    /// <summary>One line: a mark, the words, a quiet end. The page it opens is lit.</summary>
    private sealed record Item(string Key, string Title)
    {
        public bool On { get; init; }
        public Icon? Mark { get; init; }
        public Many<Person>? People { get; init; }
        /// <summary>At work or waiting, so its words stand out of the rest.</summary>
        public bool Lit { get; init; }
        public bool Faint { get; init; }
        /// <summary>How many things there wait on the person.</summary>
        public int Waiting { get; init; }
        public string Trail { get; init; } = "";
        public bool TrailWaits { get; init; }
        /// <summary>How many files its copy of the repository has that its branch does not.</summary>
        public int? InCopy { get; init; }
        public string Help { get; init; } = "";
        public Place Place { get; init; }
        /// <summary>How many things it handed out, and whether they are listed under it; null where that is not said.</summary>
        public (int Count, bool Open)? Gave { get; init; }
    }

    private Keyed Row(Item item, Screen to) => Row(item, () => Store.Open(to));

    /// <param name="unfold">Lists what it handed out, or folds that (<see cref="Item.Gave"/>).</param>
    private static Keyed Row(Item item, Action click, Action? unfold = null) => new(item.Key, item, () =>
    {
        var under = item.Place is Place.Under or Place.UnderLast;
        Brush quiet = item.On ? Theme.Dim : Theme.Faint;
        FrameworkElement mark = item.People is { } people ? Parts.People(people, item.Lit)
            : new Grid { Width = 16, Children = { item.Mark is { } icon ? Parts.Symbol(icon, 14, item.On ? Theme.Accent : Theme.Dim) : new Border() } };
        var line = Parts.Row(9, 1, mark, Parts.Text(item.Title, under ? Face.Note : null, item.Faint ? quiet : item.On || item.Lit ? Theme.Ink : Theme.Dim),
            item.InCopy is { } files ? Parts.Line(4, Parts.Symbol(Icon.Copy, 11, quiet), Parts.Text($"{files}", Face.Fine, quiet)) : null,
            item.Gave is var (count, open) && unfold is not null ? Gave(item.Title, count, open, unfold) : null,
            item.Trail.Length == 0 ? null : Parts.Text(item.Trail, item.TrailWaits ? Face.FineStrong : Face.Fine, item.TrailWaits ? Theme.You : quiet),
            Parts.Waiting(item.Waiting));
        var button = Parts.Entry(line, item.Title, item.On, click, item.Place == Place.Inside ? Inset : 0);
        if (under) (line.Padding, line.MinHeight) = (new(4, 0, 8, 0), 28);
        if (item.Help.Length > 0) ToolTipService.SetToolTip(button, item.Help);
        return Stood(button, item.Place);
    });

    private static Grid Head(string title, UIElement? action = null)
    {
        var head = Parts.Row(8, 0, Parts.Heading(Parts.Text(title, Face.Note, Theme.Faint)), action);
        (head.Padding, head.MinHeight, head.Margin) = (new(8, 0, 2, 0), 28, new(0, 12, 0, 2));
        return head;
    }

    /// <summary>A project's name over what was done in it, a title: a click opens its page, the arrow after it folds what is in it, the plus starts something there.</summary>
    private Grid ProjectHead(SidebarView.Group p, bool folded, bool on)
    {
        var quiet = on ? Theme.Dim : Theme.Faint;
        var arrow = Parts.Symbol(folded ? Icon.ChevronRight : Icon.ChevronDown, folded ? L.Text($"展开 {p.Name}") : L.Text($"折叠 {p.Name}"), () => Model.Fold(p.Id), quiet, 10);
        var head = Parts.Row(0, 0, Moves(p.Id, new ProjectName(p.Name, () => Store.Open(new Screen.Project(p.Id)), KeyedPanel.Renamed(arrow, "fold"))),
            folded && p.Waiting > 0 ? Parts.Text($"{p.Waiting}", Face.FineStrong, Theme.You) : null,
            Popover.Under(Parts.Symbol(Icon.Plus, L.Text($"在 {p.Name} 里新建"), () => { }, quiet, 12), 270, close => Adds(p, close), most: 360));
        (head.CornerRadius, head.Margin) = (Radius.Control, new(0, ProjectDrag.Gap, 0, 0));
        head.Background = on ? Theme.Picked : Theme.Clear;
        return Menus.On(head, () => Store.Project(p.Id) is { } project ? ProjectMenu.Of(stores, project) : []);
    }

    /// <summary>What can be started in a project: a chat with 项目主控, with anyone or a team, and a Loop.</summary>
    private StackPanel Adds(SidebarView.Group p, Action close)
    {
        Button Row(string title, string detail, FrameworkElement lead, Action go) => PickList.Row(title, detail, on: false, enabled: true, lead, () =>
        {
            close();
            go();
        });
        var projectHub = Store.ProjectHub;
        var who = projectHub is null ? null : Store.Person(new(One.Kind.Employee, projectHub.Employee));
        return Parts.Column(0, PickList.Section(L.Text($"在 {p.Name} 里新建")),
            projectHub is null || who is null ? null : Row(who.Name, projectHub.Line, new Avatar(Store, who, 20), () => Store.Talk(projectHub, p.Id)),
            Row(L.Text("对话或团队任务"), L.Text("选一个人是对话，选几个人是团队"), Mark(Icon.Plus), () => Store.Open(new Screen.Start(new(p.Id)))),
            Row(L.Text("值班"), L.Text("让一个人按时间来看一眼"), Mark(Icon.Clock), () => Store.Show(new LoopSheet(p.Id))));

        static FrameworkElement Mark(Icon icon)
        {
            var mark = Parts.Symbol(icon, 14, Theme.Dim);
            mark.Width = 20;
            return mark;
        }
    }

    /// <summary>A repository on its way in, or one that did not come.</summary>
    private static StackPanel Cloning(SidebarView.Clone clone)
    {
        FrameworkElement mark = clone.Failed ? Parts.Symbol(Icon.Warning, 14, Theme.Del) : new ProgressRing { Width = 14, Height = 14 };
        var row = Parts.Column(2, Parts.Row(9, 1, mark, Parts.Text(clone.Name, Face.Strong), Parts.Text(clone.Line, Face.Fine, Theme.Faint)),
            clone.Why is { } why ? Parts.Text(why, Face.Fine, Theme.Del, wrap: true) : null);
        row.Padding = new(9, 4, 8, 4);
        return row;
    }
}

/// <summary>The name of a project, a button as wide as there is room, and right after the name the arrow that folds it, which a long name leaves its room.</summary>
internal sealed partial class ProjectName : Panel
{
    private readonly TextBlock name;
    private readonly Button open, arrow;

    /// <summary>What opens the project.</summary>
    public Button Opens => open;

    public ProjectName(string title, Action click, Button arrow)
    {
        name = Parts.Text(title, Face.Section);
        name.Margin = new(9, 0, arrow.Width, 0);
        open = Parts.Bare(new Grid { MinHeight = ProjectDrag.Name, Children = { name } }, title, click);
        this.arrow = arrow;
        Children.Add(open);
        Children.Add(arrow);
    }

    protected override Size MeasureOverride(Size availableSize)
    {
        open.Measure(availableSize);
        arrow.Measure(availableSize);
        return open.DesiredSize;
    }

    protected override Size ArrangeOverride(Size finalSize)
    {
        open.Arrange(new(new(), finalSize));
        // What the name asks for has the arrow's room in it.
        arrow.Arrange(new(Math.Min(name.DesiredSize.Width, finalSize.Width) - arrow.Width, 0, arrow.Width, finalSize.Height));
        return finalSize;
    }
}
