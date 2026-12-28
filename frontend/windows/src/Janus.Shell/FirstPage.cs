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

/// <summary>The start page of a Janus without a project: the one thing to do first, what can be done without it, and what is still missing before anyone can work.</summary>
internal sealed partial class FirstPage : View
{
    private readonly AppStore root;
    private readonly KeyedPanel agents = new();

    public FirstPage(AppStore root)
    {
        this.root = root;
        var column = Parts.Column(16, Parts.Heading(Parts.Text(L.Text("先加一个项目"), Face.Display, wrap: true)),
            Parts.Text(L.Text("项目就是你电脑上的一个文件夹。之后在里面选一个人或几个人来做事。"), color: Theme.Dim, wrap: true),
            new Flow
            {
                Across = 8, Down = 8,
                Children = { Parts.Primary(L.Text("选一个文件夹"), () => root.Show(new NewProjectSheet())), Parts.Plain(L.Text("先随便聊一句"), () => root.Open(new Screen.Start(StartPlace.InNone))) },
            },
            new Border { Child = agents, Background = Theme.Up, BorderBrush = Theme.Edge, BorderThickness = new(1), CornerRadius = Radius.Pane, Padding = new(18, 16, 18, 16), Margin = new(0, 6, 0, 0) });
        column.Padding = new(20, 72, 20, 30);
        Content = new ScrollViewer { Content = Parts.Middle(column, 740 + 40) };
        Watch(root, Draw, nameof(AppStore.Setup));
    }

    /// <summary>The Agents there are, or how to get one.</summary>
    private void Draw()
    {
        var there = root.Setup?.Agents ?? [];
        agents.Show([new("agents", there, () => there.Count == 0 ? None() : Parts.Column(12, [Parts.Text(L.Text("已经接入的 Agent"), Face.Strong), .. there.Select(Row)]))]);
    }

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
