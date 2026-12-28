using Janus.Base;
using Janus.Design;
using Janus.People;
using Janus.Projects;
using Janus.Settings;
using Janus.State;
using Janus.Wire;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;

namespace Janus.Shell;

/// <summary>Where something starts in whichever project the person picks: with none yet, how to get to one.</summary>
internal sealed partial class AnywherePage : View
{
    private bool? first;

    public AnywherePage(AppStores stores) => Watch(stores.Root, () =>
    {
        var none = stores.Root.Setup is { Projects.Count: 0 };
        // What is being written on the start page stays while nothing else changes.
        if (first == none) return;
        first = none;
        Content = none ? new FirstPage(stores.Root) : new StartPage(stores.Root, stores.Start, StartPlace.Anywhere);
    }, nameof(AppStore.Setup));
}

/// <summary>The start page of a Janus without a project: the steps of 「开始使用 Janus」 and what can be done without them; once that list is closed, the one thing to do first and
/// what is still missing before anyone can work.</summary>
internal sealed partial class FirstPage : View
{
    private readonly AppStore root;
    private readonly KeyedPanel page = new() { Spacing = 16, Padding = new(20, 72, 20, 30) };

    public FirstPage(AppStore root)
    {
        this.root = root;
        Content = new ScrollViewer { Content = Parts.Middle(page, 740 + 40) };
        Watch(root, Draw, nameof(AppStore.Setup), nameof(AppStore.Sidebar));
    }

    private void Draw()
    {
        var there = root.Setup?.Agents ?? [];
        page.Show(root.Sidebar.GetStarted is { } list
            ? [new("get-started", list, () => Steps(list)), new("ways", null, () => new Flow { Across = 8, Down = 8, Children = { Chat(), SetupLine.Ask(root) } })]
            : [new("project", null, Project), new("agents", there, () => Boxed(there.Count == 0 ? None() : Parts.Column(12, [Parts.Text(L.Text("已经接入的 Agent"), Face.Strong), .. there.Select(Row)])))]);
    }

    /// <summary>The steps to the first result.</summary>
    private StackPanel Steps(GetStarted list) => Parts.Column(16,
        Parts.Row(10, 0, Parts.Line(10, Parts.Heading(Parts.Text(list.Title, Face.Display)), Parts.Text(list.Count, color: Theme.Faint)), GetStartedList.Close(root)),
        new Border { Child = GetStartedList.Steps(root, list), Background = Theme.Up, BorderBrush = Theme.Edge, BorderThickness = new(1), CornerRadius = Radius.Pane, Padding = new(8) });

    private StackPanel Project() => Parts.Column(16, Parts.Heading(Parts.Text(L.Text("先加一个项目"), Face.Display, wrap: true)),
        Parts.Text(L.Text("项目就是你电脑上的一个文件夹。之后在里面选一个人或几个人来做事。"), color: Theme.Dim, wrap: true),
        new Flow { Across = 8, Down = 8, Children = { Parts.Primary(L.Text("选一个文件夹"), () => root.Show(new NewProjectSheet())), Chat() } });

    private Button Chat() => Parts.Plain(L.Text("先随便聊一句"), () => root.Open(new Screen.Start(StartPlace.InNone)));

    private static Border Boxed(UIElement agents) =>
        new() { Child = agents, Background = Theme.Up, BorderBrush = Theme.Edge, BorderThickness = new(1), CornerRadius = Radius.Pane, Padding = new(18, 16, 18, 16), Margin = new(0, 6, 0, 0) };

    private StackPanel None() => Parts.Column(12, Parts.Text(L.Text("还没有接入 Agent"), Face.Strong),
        Parts.Text(L.Text("干活的是你自己的 Codex、Claude Code 这样的 Agent。接入一个就能开始，可以自己接，也可以让你终端里的 Agent 来配。"), color: Theme.Dim, wrap: true),
        new Flow { Across = 8, Down = 8, Children = { Parts.Plain(L.Text("接入一个 Agent"), () => root.OpenSettings(SettingsTab.Agents)), SetupLine.Ask(root) } });

    private Grid Row(Json agent)
    {
        var (id, name) = (agent["id"].Str, agent["name"].Str);
        var missing = agent["unavailable"].String;
        var set = Parts.Named(Parts.Plain(L.Text("设置"), () => root.Show(new AgentSheet(id))), L.Text($"设置 {name}"));
        return Parts.Row(8, 1, new Avatar(root, root.Person(new One(One.Kind.Agent, id)), 26),
            Parts.Row(8, 1, Parts.Text(name), Parts.Text(missing ?? agent["pill"]["text"].Str, color: missing is null ? Theme.Faint : Theme.You, wrap: true)), set);
    }
}
