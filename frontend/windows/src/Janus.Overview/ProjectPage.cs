using Janus.Base;
using Janus.Design;
using Janus.People;
using Janus.State;
using Janus.Wire;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;

namespace Janus.Overview;

/// <summary>A project, all of it on one page: a line to start something from, what waits on the person and everything done here, and beside it who watches it, what is
/// remembered of it, and what everyone working here is given.</summary>
public sealed partial class ProjectPage : View
{
    /// <summary>How many of its memories show here.</summary>
    private const int Remembered = 3;

    private readonly AppStores stores;
    private readonly string id;
    private readonly KeyedPanel page = new(), head = new(), aside = new() { Spacing = 26 };
    private readonly UIElement body;
    private string? looked;
    /// <summary>What its folder is, as the server says: its branch, or that it is not a repository.</summary>
    private FolderFound? folder;

    private AppStore Store => stores.Root;

    public ProjectPage(AppStores stores, string id)
    {
        (this.stores, this.id) = (stores, id);
        var columns = new Columns { Side = 334, LeastMain = 460, Between = 40, Margin = new(0, 26, 0, 0) };
        columns.Children.Add(new RecordsPart(Store, $"/api/records?project={Api.Q(id)}"));
        columns.Children.Add(aside);
        body = Parts.Column(0, head, columns);
        Watch(Store, Draw, nameof(AppStore.Setup));
        Watch(stores.Loops, DrawAside);
        Watch(stores.Memory, DrawAside);
        // One that is gone has none to read.
        Watch(stores.Steward, DrawAside, nameof(StewardStore.Read));
        if (Store.Project(id) is null) return;
        _ = stores.Memory.Load(id);
        if (!stores.Steward.Read.Asked) _ = stores.Steward.Load();
    }

    private void Draw()
    {
        if (Store.Project(id) is not { } project)
        {
            Show("gone", L.Text("项目不在了"), Parts.Column(6, Parts.Text(L.Text("项目不在了"), Face.Display),
                Parts.Text(L.Text("它已经从 Janus 里删除，项目文件夹没有动。想接着用，就用这个文件夹再新建一个项目。"), color: Theme.Dim, wrap: true)), null, 760);
            return;
        }
        if (looked != project.Path) Look(project.Path);
        Show("project", project.Name, body, Menus.More(L.Text("项目操作"), () => Store.Project(id) is { } now ? ProjectMenu.Of(stores, now) : []), 1040);
        head.Show([
            new("name", project.Name, () => Parts.Heading(Parts.Text(project.Name, Face.Display))),
            new("folder", (project.Path, folder), () => Where(project.Path)),
            new("quick", (project.Name, project.Who, project.WhoName, project.Who is { } who ? Store.Person(who) : null, Store.ProjectHub, ProjectHub), () => Starts(project)),
        ]);
        DrawAside();
    }

    private string? shown;

    /// <summary>The page under its bar, laid out again only when its name changed or the project went.</summary>
    private void Show(string what, string title, UIElement content, UIElement? menu, double width)
    {
        if (shown == what + title) return;
        shown = what + title;
        // What stays comes out of the page it was in first.
        page.Show([]);
        page.Show([new("content", null, () => content)]);
        Content = Parts.Page(title, Detached(page), menu, width);
    }

    private static T Detached<T>(T element) where T : FrameworkElement
    {
        if (element.Parent is Border old) old.Child = null;
        return element;
    }

    private async void Look(string path)
    {
        looked = path;
        var found = await Store.Inspect(path);
        if (looked != path) return;
        folder = found;
        if (IsLoaded) Draw();
    }

    private Flow Where(string path)
    {
        var where = new Flow { Across = 14, Margin = new(0, 6, 0, 0) };
        where.Children.Add(Menus.On(PathLine.Of(Format.Path(path), color: Theme.Dim), () => [ProjectMenu.CopyPath(Store, path)]));
        if (folder?.Branch is { } branch) where.Children.Add(Parts.Line(4, Parts.Branch(), Parts.Text(branch, Face.MonoText, Theme.Dim)));
        else if (folder is { Exists: true, Git: false }) where.Children.Add(Parts.Text(L.Text("不是 Git 仓库"), color: Theme.Dim));
        if (folder is { Exists: false }) where.Children.Add(Parts.Text(L.Text("文件夹不见了"), color: Theme.Del));
        return where;
    }

    /// <summary>Looks like the box to write in, and goes to it.</summary>
    private Person? ProjectHub => Store.ProjectHub is { } projectHub ? Store.Person(new(One.Kind.Employee, projectHub.Employee)) : null;

    /// <summary>The box, and beside it the way straight to a chat with 项目主控.</summary>
    private Grid Starts(Project project)
    {
        Button? talk = null;
        if (Store.ProjectHub is { } projectHub && ProjectHub is { } who)
        {
            var name = Parts.Text(who.Name);
            name.MaxWidth = 140;
            var line = Parts.Line(8, new Avatar(Store, who, 22), name);
            (line.Padding, line.MinHeight, line.Background, line.CornerRadius, line.BorderBrush, line.BorderThickness) = (new(14, 0, 14, 0), 48, Theme.Up, Radius.Pane, Theme.Line2, new(1));
            talk = Parts.Bare(line, projectHub.Talk, () => Store.Talk(projectHub, project.Id));
            talk.CornerRadius = Radius.Pane;
            ToolTipService.SetToolTip(talk, projectHub.Line);
        }
        var starts = Parts.Row(8, 0, Quick(project), talk);
        starts.Margin = new(0, 20, 0, 0);
        return starts;
    }

    private Button Quick(Project project)
    {
        var words = project.Who is null ? L.Text($"在 {project.Name} 里做点什么") : L.Text($"在 {project.Name} 里做点什么，默认交给 {project.WhoName}");
        var line = Parts.Row(10, 1, project.Who is { } who ? new Avatar(Store, Store.Person(who), 22) : null, Parts.Text(words, color: Theme.Faint), Parts.Symbol(Icon.Send, 14, Theme.Faint));
        (line.Padding, line.MinHeight, line.Background, line.CornerRadius, line.BorderBrush, line.BorderThickness) = (new(14, 0, 14, 0), 48, Theme.Up, Radius.Pane, Theme.Line2, new(1));
        var quick = Parts.Bare(line, words, () => Store.Open(new Screen.Start(new(project.Id))));
        (quick.HorizontalAlignment, quick.CornerRadius) = (HorizontalAlignment.Stretch, Radius.Pane);
        return quick;
    }

    private void DrawAside()
    {
        if (Store.Project(id) is not { } project) return;
        Many<Loop> loops = [.. stores.Loops.Of(id)];
        var memories = stores.Memory.Of(id)?.All ?? [];
        aside.Show([
            new("loops", loops, () => Part(Lines.Title(L.Text("值班"), action: Parts.Symbol(Icon.Plus, L.Text("新建值班"), () => Store.Show(new LoopSheet(id)))), loops.Count == 0 ? Quiet(L.Text("项目主控按时间来看一眼，有事再派出去。")) : null,
                loops.Select(l => Lines.Line(null, Lines.Two(l.Title, l.When), label: l.Title, click: () => stores.Loops.Open(l))))),
            new("memory", memories, () => Part(
                Lines.Title(L.Text("项目记忆"), action: Parts.Link(memories.Count == 0 ? L.Text("打开") : L.Text($"全部 {memories.Count} 条"), () => Store.Open(new Screen.Memory(id)))),
                memories.Count == 0 ? Quiet(L.Text("在这里做事时记下来的事实、决定和坑。谁来做，要用时都查得到。")) : null,
                memories.Take(Remembered).Select(m => Lines.Line(Parts.Tag(m.Kind), Parts.Text(m.Title, color: Theme.Dim, wrap: true))))),
            new("shared", project.SharedContext, () => Part(
                Lines.Title(L.Text("共享资料"), action: Parts.Link(project.SharedContext.Length == 0 ? L.Text("写一份") : L.Text("修改"), () => _ = Store.EditSharedContext(id))),
                Quiet(project.SharedContext.Length == 0 ? L.Text("写给每个人看的背景：产品是什么、有哪些约定。") : project.SharedContext), [])),
            .. stores.Steward.Direct(id) is { } direct ? new[] { new Keyed("steward", direct, () => Steward(direct)) } : [],
        ]);
    }

    private StackPanel Steward(bool direct) => Part(Lines.Title(L.Text("管家")), null,
        [Lines.Line(null, Lines.Two(L.Text("让管家直接开工"), L.Text("打开：你让它做的事马上开始。关着：先给你看草稿，你点「派出」才开始。")),
            new Switch(L.Text("让管家直接开工"), direct, on => stores.Steward.SetDirect(id, on)) { VerticalAlignment = VerticalAlignment.Center })]);

    private static StackPanel Part(UIElement title, UIElement? says, IEnumerable<UIElement> lines) => Parts.Column(0, [title, says, .. lines]);

    private static TextBlock Quiet(string words)
    {
        var text = Parts.Text(words, color: Theme.Dim, wrap: true);
        (text.MaxLines, text.TextTrimming) = (6, TextTrimming.CharacterEllipsis);
        return text;
    }
}
