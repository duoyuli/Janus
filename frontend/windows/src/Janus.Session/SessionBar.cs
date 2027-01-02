using Janus.Base;
using Janus.Design;
using Janus.People;
using Janus.State;
using Janus.Wire;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;

namespace Janus.Session;

/// <summary>Over a task or a chat: the project it is in and its title, how it stands, and what can be done to the whole of it.</summary>
public sealed partial class SessionBar : View
{
    private readonly RecordModel run;
    private readonly KeyedPanel crumb = Part(), title = Part(), standing = Part(), into = Part(), faces = Part(), more = Part();
    /// <summary>Something is open under one of its buttons.</summary>
    private bool opened;
    /// <summary>The title is being changed here. The lists have a field of their own for it (`AppStore.Renaming`).</summary>
    private bool renaming;

    private readonly UIElement? tools;
    /// <summary>There is no room for the title beside all of it: what can be done is in the menu, and the project only in the sidebar.</summary>
    private bool narrow;

    /// <param name="tools">What can be done to the whole of a task.</param>
    /// <param name="toggles">What opens the panel.</param>
    public SessionBar(RecordModel run, UIElement? tools = null, UIElement? toggles = null)
    {
        (this.run, this.tools) = (run, tools);
        SizeChanged += (_, e) => Fit(e.NewSize.Width);
        Content = Menus.On(new Border { Child = Parts.Row(8, 0, Parts.Row(0, 1, crumb, title, standing, into, faces, more), tools, toggles), Padding = new(24, 6, 14, 6), MinHeight = 49, Background = Theme.Clear, BorderBrush = Theme.Line, BorderThickness = new(0, 0, 0, 1) }, Items);
        Watch(run, Draw, nameof(RecordModel.View), nameof(RecordModel.Loaded), nameof(RecordModel.Live), nameof(RecordModel.Project), nameof(RecordModel.Replay));
    }

    private static KeyedPanel Part() => new() { VerticalAlignment = VerticalAlignment.Center };

    private void Fit(double width)
    {
        if (tools is null || narrow == width < 640) return;
        narrow = !narrow;
        tools.Visibility = narrow ? Visibility.Collapsed : Visibility.Visible;
        Draw();
    }

    /// <summary>Each part is made again only when it says something else: what is open under another one stays open.</summary>
    private void Draw()
    {
        var (view, project, people, live) = (run.View, run.Project, run.People, run.Replay is null);
        var (place, crew) = (view.May("project"), view.May("crew"));
        Put(crumb, narrow ? null : project, () => Parts.Crumb(project!.Value.Name, () => run.Root.Open(new Screen.Project(project.Value.Id))));
        // What is typed in the field stays while the record goes on.
        Put(title, renaming ? "renaming" : (view.Title, run.Loaded, live), () => renaming ? Field() : Title(view.Title));
        if (live) Put(standing, view.Standing is { } now ? (now, view.Subtitle, view.Mentions.Count > 0, run.Ticks, view.Team.Start) : null, () => Standing(view.Standing!));
        else Put(standing, "replay", () => Parts.Text(L.Text("回放"), Face.Note, Theme.Dim));
        // The button something is open under is made again once that is closed: it would go with it.
        if (!opened)
        {
            Put(into, run.Loaded && project is null && view.Chat && live ? place : null, () => Place(place));
            Put(faces, run.Loaded && people.Count > 0 ? (new Many<Person>([.. people]), project is not null, crew, view.Chat) : null, () => People(people, project is not null, crew));
        }
        Put(more, run.Loaded ? "more" : null, () => Menus.More(L.Text("更多"), Items));
        var first = true;
        foreach (var part in new[] { crumb, title, standing, into, faces, more })
        {
            part.Margin = new(first || part.Children.Count == 0 ? 0 : 8, 0, 0, 0);
            first &= part.Children.Count == 0;
        }
    }

    /// <summary><paramref name="content"/> is what it shows; null for nothing.</summary>
    private static void Put(KeyedPanel part, object? content, Func<UIElement> make) => part.Show(content is null ? [] : [new Keyed("part", content, make)]);

    /// <summary><paramref name="content"/> opens under <paramref name="button"/>, which stays until that is closed.</summary>
    private Button Opens(Button button, double width, Func<Action, UIElement> content)
    {
        button.Click += (_, _) =>
        {
            opened = true;
            Popover.Open(button, width, content, closed: () =>
            {
                opened = false;
                Draw();
            });
        };
        return button;
    }

    /// <summary>What waits on the person, which a click goes to; else the clock while it works; else how it stands.</summary>
    private FrameworkElement Standing(Pill standing)
    {
        var (view, waits) = (run.View, standing.Tone is Tone.Amber or Tone.Red);
        if (standing.Tone == Tone.Blue && run.Ticks)
        {
            var clock = Parts.Ticking(() => Format.Dur(Format.NowMs() - view.Team.Start), Face.MonoText, Theme.Dim);
            ToolTipService.SetToolTip(clock, standing.Text);
            return clock;
        }
        var words = Parts.Text(waits ? standing.Text : view.Subtitle ?? standing.Text, Face.Note, waits ? Theme.You : Theme.Dim);
        if (!waits || view.Mentions.Count == 0) return words;
        var next = Parts.Bare(words, standing.Text, run.NextMention);
        next.Padding = new(4, 2, 4, 2);
        ToolTipService.SetToolTip(next, L.Text("到对话里等你处理的地方，再点看下一件"));
        return next;
    }

    /// <summary>A click on the title changes it: the name alone, what is worked toward stays.</summary>
    private Button Title(string title)
    {
        var words = Parts.Heading(Parts.Text(title, Face.Strong));
        // While the pointer or the focus is there: what a click does.
        var pencil = Parts.Symbol(Icon.Write, 11, Theme.Faint);
        pencil.Opacity = 0;
        var button = Parts.Bare(Parts.Row(6, 0, words, pencil), title, () => Rename(true));
        void Over(bool on) => pencil.Opacity = on ? 1 : 0;
        button.PointerEntered += (_, _) => Over(button.IsEnabled);
        button.PointerExited += (_, _) => Over(false);
        button.GotFocus += (_, _) => Over(button.FocusState == FocusState.Keyboard);
        button.LostFocus += (_, _) => Over(false);
        button.HorizontalAlignment = HorizontalAlignment.Left;
        button.IsEnabled = run.Loaded && run.Replay is null;
        ToolTipService.SetToolTip(button, L.Text($"{title}\n点一下改名字，目标不变"));
        return button;
    }

    /// <summary>In the title's place, as wide as there is room for up to a title's length: a field that is merely kept that narrow stands in the middle.</summary>
    private Grid Field()
    {
        var field = new RenameField(run.View.Title, run.Root.KeepTitle, title =>
        {
            Rename(false);
            _ = run.Root.Rename(run.Id, run.Owner, title);
        }, () => Rename(false));
        return new() { ColumnDefinitions = { new() { Width = new(1, GridUnitType.Star), MaxWidth = 420 } }, Children = { field } };
    }

    private void Rename(bool on)
    {
        renaming = on;
        Draw();
    }

    // MARK: Who is on it

    /// <summary>Who is on it, and the way to bring in more.</summary>
    private FrameworkElement People(IReadOnlyList<Person> people, bool placed, Allowed may)
    {
        var chat = run.View.Chat;
        var faces = new Avatars(run.Root, people, 18, 4) { VerticalAlignment = VerticalAlignment.Center };
        if (!placed || !may.Ok)
        {
            var held = new Border { Child = faces, Background = Theme.Clear, Padding = new(8, 0, 8, 0) };
            var names = string.Join(L.Text("、"), people.Select(p => p.Name));
            ToolTipService.SetToolTip(held, may.Why.Length > 0 ? $"{names}\n{may.Why}" : names);
            return held;
        }
        var label = chat ? L.Text("拉人一起做") : L.Text("加人或换人");
        var button = Parts.Bare(Parts.Line(6, faces, chat ? Parts.Text(L.Text("拉人"), Face.Note, Theme.Dim) : null, Parts.Symbol(Icon.Plus, 11, Theme.Dim)), label, () => { });
        ToolTipService.SetToolTip(button, label);
        return Opens(button, 560, close => new CrewPicker(run, close));
    }

    // MARK: Into a project

    /// <summary>A temporary chat goes into a project; while it cannot, the reason is under the pointer.</summary>
    private Grid Place(Allowed may)
    {
        var button = Opens(Parts.Bare(Parts.Line(6, Parts.Symbol(Icon.Folder, 13, Theme.Dim), Parts.Text(L.Text("放进项目"), Face.Note, Theme.Dim)), L.Text("放进项目"), () => { }), 290, Projects);
        button.IsEnabled = may.Ok;
        // A button that is off has no tip of its own.
        var held = new Grid { Background = Theme.Clear, Children = { button } };
        if (may.Why.Length > 0) ToolTipService.SetToolTip(held, may.Why);
        return held;
    }

    private StackPanel Projects(Action close)
    {
        var said = Parts.Text(L.Text("聊过的内容和写好的文件一起带过去，之后就在项目的文件夹里干活。"), Face.Note, Theme.Dim, wrap: true);
        said.Margin = new(9, 0, 9, 6);
        var list = Parts.Column(0, PickList.Section(L.Text("放进哪个项目")), said);
        foreach (var project in run.Root.Projects)
        {
            list.Children.Add(PickList.Row(project.Name, Format.Path(project.Path), on: false, enabled: true, lead: null, () =>
            {
                close();
                _ = run.MoveTo(project);
            }, place: true));
        }
        if (run.Root.Projects.Count == 0) list.Children.Add(new Border { Padding = new(9), Child = Parts.Text(L.Text("还没有项目，先在侧栏新建一个。"), Face.Note, Theme.Faint, wrap: true) });
        return list;
    }

    // MARK: The menu

    private IEnumerable<MenuFlyoutItemBase> Items()
    {
        if (!run.Loaded) yield break;
        var (view, root) = (run.View, run.Root);
        if (narrow)
        {
            yield return Menus.Item(L.Text("目标"), () => root.Show(new GoalSheet(run)));
            if (run.MayTurn) yield return Menus.Item(view.Team.Paused ? L.Text("继续") : L.Text("暂停"), () => _ = run.TurnPause());
            if (view.May("cancel").Ok) yield return Menus.Item(L.Text("停止"), () => _ = run.Stop());
            yield return new MenuFlyoutSeparator();
        }
        yield return Menus.Item(L.Text("重命名"), () => Rename(true), enabled: run.Replay is null);
        if (view.MergeTargets.Count > 1 && run.Replay is null)
        {
            var into = new MenuFlyoutSubItem { Text = L.Text("结果合并到哪里") };
            foreach (var target in view.MergeTargets) into.Items.Add(Parts.Pick(target.Label, target.Chosen, () => _ = run.MergeInto(target)));
            yield return into;
        }
        if (run.Project is { } project && root.Project(project.Id) is not null)
        {
            yield return Menus.Item(L.Text("在这个项目里新建"), () => root.Open(new Screen.Start(new(project.Id))));
            if (root.ProjectHub is { } projectHub) yield return Menus.Item(projectHub.Talk, () => root.Talk(projectHub, project.Id));
        }
        yield return Menus.Item(L.Text("在文件资源管理器中显示"), () => root.Services.Effects.Reveal(view.Workdir), enabled: Directory.Exists(view.Workdir));
        yield return new MenuFlyoutSeparator();
        var whole = new ToggleMenuFlyoutItem { Text = L.Text("显示全部过程"), IsChecked = root.WholeProcess };
        whole.Click += (_, _) => root.WholeProcess = !root.WholeProcess;
        yield return whole;
        if (view.Summary is not null) yield return Menus.Item(L.Text("复制交付摘要"), run.CopySummary);
        if (run.Owner == Owner.Run) yield return Menus.Item(L.Text("查看审计日志"), () => run.ShowAudit());
        yield return Menus.Item(L.Text("导出审计日志…"), () => _ = run.Export());
        yield return new MenuFlyoutSeparator();
        yield return Menus.Item(L.Text("删除…"), () => _ = run.Delete(), destroys: true, enabled: view.May("delete").Ok);
    }
}
