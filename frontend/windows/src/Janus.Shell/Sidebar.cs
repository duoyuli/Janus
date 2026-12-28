using Janus.Base;
using Janus.Design;
using Janus.State;
using Janus.Wire;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Media;

namespace Janus.Shell;

/// <summary>The left of the window: where to start something, what waits, the steward, then the projects with what was last done in each, as the server lays them out
/// (`GET /api/sidebar`).</summary>
internal sealed partial class Sidebar : View
{
    /// <summary>How far what is in a project is set in: its marks stand under the project's name.</summary>
    private const double Inset = 20;

    private readonly AppStores stores;
    private readonly KeyedPanel entries = new(), list = new() { Padding = new(0, 0, 0, 10) }, foot = new();

    private AppStore Store => stores.Root;
    private SidebarModel Model => stores.Sidebar;

    public Sidebar(AppStores stores)
    {
        this.stores = stores;
        var grid = new Grid { Padding = new(8, 4, 8, 8) };
        foreach (var height in new[] { GridLength.Auto, new(1, GridUnitType.Star), GridLength.Auto }) grid.RowDefinitions.Add(new() { Height = height });
        var scroll = new ScrollViewer { Content = list, HorizontalScrollBarVisibility = ScrollBarVisibility.Disabled };
        foreach (var (part, row) in new (FrameworkElement, int)[] { (entries, 0), (scroll, 1), (foot, 2) })
        {
            Grid.SetRow(part, row);
            grid.Children.Add(part);
        }
        Content = grid;
        Watch(Store, Draw, nameof(AppStore.Sidebar), nameof(AppStore.Screen), nameof(AppStore.ShowingSettings), nameof(AppStore.Pending), nameof(AppStore.ServiceLostAt));
        Watch(Model, Draw, nameof(SidebarModel.Grouping), nameof(SidebarModel.Folded));
    }

    private Screen? On => Store.ShowingSettings ? null : Store.Screen;

    private void Draw()
    {
        var byProject = Model.Grouping == SidebarModel.By.Project;
        entries.Show([
            Row(new("start", L.Text("新建")) { On = On is Screen.Start(var place) && place == StartPlace.Anywhere, Mark = Icon.Plus }, new Screen.Start(StartPlace.Anywhere)),
            Row(new("inbox", L.Text("收件箱")) { On = On is Screen.Inbox, Mark = Icon.Inbox, Waiting = Store.Pending }, new Screen.Inbox()),
            Row(new("steward", L.Text("管家")) { On = On is Screen.Steward, Mark = Icon.Steward }, new Screen.Steward()),
            new("head", byProject, () => Head(byProject ? L.Text("项目") : L.Text("按状态"),
                Parts.Symbol(Icon.Filter, byProject ? L.Text("改为按状态分组") : L.Text("改为按项目分组"), () => Model.Grouping = byProject ? SidebarModel.By.State : SidebarModel.By.Project, Theme.Faint))),
        ]);
        list.Show(byProject ? ByProject() : ByState());
        var lost = Store.ServiceLostAt is not null;
        foot.Show([
            .. Store.ServerNotice is { } notice ? [new Keyed("notice", notice, () => new Border { Child = Parts.Text(notice, Face.Fine, Theme.You, wrap: true), Padding = new(8, 4, 8, 4) })] : Array.Empty<Keyed>(),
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
                yield return Row(new("loops " + p.Id, L.Text("值班")) { On = On is Screen.Loops(var l) && l == p.Id, Mark = Icon.Clock, Waiting = loops.Waiting, Trail = loops.Line, Inside = true }, new Screen.Loops(p.Id));
            if (p.Records.Count == 0 && p.More == 0)
                yield return Row(new("empty " + p.Id, L.Text("还没有内容，从这里开始")) { Faint = true, Inside = true }, new Screen.Start(new(p.Id)));
            foreach (var r in p.Records) yield return Record(r, inside: true);
        }
        yield return new("loose", null, () => Head(L.Text("临时对话"), Parts.Symbol(Icon.Plus, L.Text("新建临时对话"), () => Store.Open(new Screen.Start(StartPlace.InNone)), Theme.Faint)));
        foreach (var r in side.Loose) yield return Record(r, inside: false);
    }

    private IEnumerable<Keyed> ByState()
    {
        foreach (var g in Store.Sidebar.ByState)
        {
            yield return new("state " + g.Id, g.Name, () => Head(g.Name));
            foreach (var r in g.Records) yield return Record(r, inside: false);
        }
    }

    private Keyed Record(RecordRow r, bool inside)
    {
        var help = string.Join('\n', new[] { r.Title, inside ? "" : r.ProjectName ?? "", string.Join(L.Text("、"), r.People.Select(p => p.Name)), r.Label.Text }.Where(s => s.Length > 0));
        return Row(new("record " + r.Id, r.Title)
        {
            On = On is Screen.Record(var id, _) && id == r.Id, People = r.People, Lit = r.AtWork || r.Waiting > 0, Trail = r.Time, TrailWaits = r.Waiting > 0, Help = help, Inside = inside,
        }, new Screen.Record(r.Id, r.Owner));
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
        public string Help { get; init; } = "";
        /// <summary>In a project, set in under its name.</summary>
        public bool Inside { get; init; }
    }

    private Keyed Row(Item item, Screen to) => Row(item, () => Store.Open(to));

    private static Keyed Row(Item item, Action click) => new(item.Key, item, () =>
    {
        Brush quiet = item.On ? Theme.Dim : Theme.Faint;
        FrameworkElement mark = item.People is { } people ? Parts.People(people, item.Lit)
            : new Grid { Width = 16, Children = { item.Mark is { } icon ? Parts.Symbol(icon, 14, item.On ? Theme.Accent : Theme.Dim) : new Border() } };
        var line = Parts.Row(9, 1, mark, Parts.Text(item.Title, color: item.Faint ? quiet : item.On || item.Lit ? Theme.Ink : Theme.Dim),
            item.Trail.Length == 0 ? null : Parts.Text(item.Trail, item.TrailWaits ? Face.FineStrong : Face.Fine, item.TrailWaits ? Theme.You : quiet),
            item.Waiting == 0 ? null : Parts.Named(Parts.Text($"{item.Waiting}", Face.FineStrong, Theme.You), L.Text($"{item.Waiting} 件待处理")));
        (line.Padding, line.MinHeight, line.CornerRadius) = (new(item.Inside ? 9 + Inset : 9, 0, 8, 0), 32, Radius.Control);
        if (item.On) line.Background = Theme.Picked;
        var button = Parts.Bare(line, item.Title, click);
        button.HorizontalAlignment = HorizontalAlignment.Stretch;
        if (item.On) AutomationProperties.SetItemStatus(button, L.Text("当前页面"));
        if (item.Help.Length > 0) ToolTipService.SetToolTip(button, item.Help);
        return button;
    });

    private static Grid Head(string title, UIElement? action = null)
    {
        var head = Parts.Row(8, 0, Parts.Heading(Parts.Text(title, Face.Note, Theme.Faint)), action);
        (head.Padding, head.MinHeight, head.Margin) = (new(8, 0, 2, 0), 28, new(0, 12, 0, 2));
        return head;
    }

    /// <summary>A project's name over what was done in it: a click opens its page, the arrow folds it, the plus starts something there.</summary>
    private Grid ProjectHead(SidebarView.Group p, bool folded, bool on)
    {
        var quiet = on ? Theme.Dim : Theme.Faint;
        var name = Parts.Text(p.Name, Face.Strong);
        name.Margin = new(4, 0, 0, 0);
        var open = Parts.Bare(new Grid { MinHeight = 32, Children = { name } }, p.Name, () => Store.Open(new Screen.Project(p.Id)));
        open.HorizontalAlignment = HorizontalAlignment.Stretch;
        var head = Parts.Row(0, 1,
            Parts.Symbol(folded ? Icon.ChevronRight : Icon.ChevronDown, folded ? L.Text($"展开 {p.Name}") : L.Text($"折叠 {p.Name}"), () => Model.Fold(p.Id), quiet, 10),
            open, folded && p.Waiting > 0 ? Parts.Text($"{p.Waiting}", Face.FineStrong, Theme.You) : null,
            Parts.Symbol(Icon.Plus, L.Text($"在 {p.Name} 里新建"), () => Store.Open(new Screen.Start(new(p.Id))), quiet, 12));
        (head.CornerRadius, head.Margin) = (Radius.Control, new(0, 4, 0, 0));
        if (on) head.Background = Theme.Picked;
        return head;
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
