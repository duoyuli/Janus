using Janus.Base;
using Janus.Design;
using Janus.People;
using Janus.Session;
using Janus.State;
using Janus.Wire;
using Microsoft.UI.Dispatching;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;

namespace Janus.Projects;

/// <summary>Where something starts: one sentence that says where and who, each picked in place, the box to write in, and where the work happens. One person makes it
/// a chat, several a team's task.</summary>
public sealed partial class StartPage : View
{
    private readonly AppStore store;
    private readonly StartStore start;
    private readonly StartPlace place;
    private readonly KeyedPanel sentence = new(), under = new() { Spacing = 6 };
    private readonly KeyedPanel settings = new() { Orientation = Orientation.Horizontal, Spacing = 2 };
    private readonly StartTeam team;
    private readonly Button go;
    private readonly Composer composer;

    public StartPage(AppStore store, StartStore start, StartPlace place)
    {
        (this.store, this.start, this.place) = (store, start, place);
        team = new(store, start) { Margin = new(0, 14, 0, 6) };
        go = Parts.Primary(L.Text("开始"), Go);
        composer = new(Parts.Row(8, 0, settings, go), 76, store.Services.Effects, t => start.Text = t, images => start.Images = images, Go, () => store.Services.SendKey,
            key => SuggestionsView.Took(start.Suggestions, key, () => { if (store.Services.SendKey == SendKey.Enter) Go(); }), stood: start.Suggestions.Stand);
        // What is offered lies over what follows: the page stays where it is, and so does the line being written.
        var column = Parts.Column(0, sentence, composer, new Grid { Children = { under, new SuggestionsView(start.Suggestions) { VerticalAlignment = VerticalAlignment.Top } } });
        column.Padding = new(20, 72, 20, 30);
        (composer.Margin, under.Margin) = (new(0, 18, 0, 8), new(4, 0, 4, 0));
        Content = new ScrollViewer { Content = Parts.Middle(column, 740 + 40) };
        start.Enter(place);
        Watch(start, Draw);
        // Who and what can be picked, and what was put right in the settings.
        Watch(store, start.Picked, nameof(AppStore.Setup));
        // Who begins next to another at work gets a copy.
        Watch(store, start.OthersMoved, nameof(AppStore.Sidebar));
        composer.Loaded += (_, _) =>
        {
            composer.TakeFocus();
            start.Prepared += Write;
        };
        composer.Unloaded += (_, _) => start.Prepared -= Write;
    }

    /// <summary>After what was clicked is closed: the list it was in gives the keyboard back to its button.</summary>
    private void Write() => DispatcherQueue.TryEnqueue(DispatcherQueuePriority.Low, () => composer.TakeFocus());

    private void Go() => _ = start.Start();

    private void Draw()
    {
        var (project, who, draft) = (start.Project, start.Who, start.Draft);
        var name = who is null ? L.Text("还没有人") : store.Name(who);
        // Made anew only when something in it reads differently: a list open under it would close.
        Many<(string, string)> places = [.. (store.Setup?.Projects ?? []).Select(p => (p.Id, p.Name))];
        // A team is told by its name: a letter written in it is no other sentence.
        sentence.Show([new("sentence", (places, project?.Id, who is Who.Team ? null : who, name), () => Sentence(project, who, name))]);
        composer.Show(start.Text, start.Suggestions.At(start.Text));
        composer.Images = start.Images;
        composer.Hint = who is Who.Preset or Who.Team ? L.Text("想要什么结果？写清楚怎样算完成，负责人会拆开派下去。") : L.Text($"想让 {name} 做什么？");
        composer.Takes = !start.Starting;
        go.IsEnabled = start.Hindrance is null && !start.Starting;
        ToolTipService.SetToolTip(go, start.Hindrance ?? L.Text("开始"));
        settings.Show(who is Who.Single
            ? (draft?.Controls ?? []).Select(c => new Keyed(c.Id, c, () => ControlMenu.Make(c, enabled: true, v => start.PickControl(c.Id, v))))
            : [new Keyed("team", null, () => Parts.Text(L.Text("每个人用自己的模型和权限"), Face.Note, Theme.Faint))]);
        under.Show(Facts(project, draft));
    }

    // MARK: Where and who, in a sentence

    private Flow Sentence(Project? project, Who? who, string name)
    {
        var (where, person) = (WorkSentence.Where, WorkSentence.Person);
        var line = project is not null ? L.Text($"在 {where} 里，交给 {person}") : place.Loose ? L.Text($"开一个临时对话，和 {person} 聊") : L.Text($"开一个 {where}，和 {person} 聊");
        return WorkSentence.Of(line, Face.Display, () => Where(project?.Name ?? L.Text("临时对话")), () => WorkSentence.Doer(store, name, Face.Display, who, teams: project is not null, start.PickWho,
            // Read as the list opens: the server's word comes after the page is there, and a sentence made anew for it would close the list.
            () => project is not null && start.Draft?.TakesOthers == true ? Gather : null));
    }

    private void Gather()
    {
        start.Gather();
        team.Gather();
    }

    private FrameworkElement Where(string name) => place.ProjectId is not null ? Parts.Text(name, Face.Display) : WorkSentence.Place(name, Face.Display, Places());

    private IEnumerable<MenuFlyoutItemBase> Places()
    {
        foreach (var p in store.Setup?.Projects ?? []) yield return Parts.Pick(p.Name, start.Project?.Id == p.Id, () => start.PickProject(p.Id));
        if (store.Setup?.Projects.Count > 0) yield return new MenuFlyoutSeparator();
        yield return Parts.Pick(L.Text("临时对话"), start.Project is null, () => start.PickProject(null));
        var make = new MenuFlyoutItem { Text = L.Text("新建项目…") };
        make.Click += (_, _) => store.Show(new NewProjectSheet());
        yield return make;
    }

    // MARK: Where the work happens, and what is worth knowing first

    private IEnumerable<Keyed> Facts(Project? project, StartDraft? draft)
    {
        if (project is null) yield return new("loose", null, () => Quiet(L.Text("在一个单独的空文件夹里聊。聊到要动手时，可以放进项目，再拉人一起做。")));
        else if (draft?.Place is { } spot)
            yield return new("place", (spot, draft.Uncommitted), () =>
            {
                var flow = new Flow { Across = 16, Children = { Fact(Parts.Symbol(Icon.Folder, 12, Theme.Dim), PathLine.Of(Format.Path(spot.Folder), color: Theme.Dim)) } };
                if (spot.Branch is { } branch) flow.Children.Add(Fact(Parts.Branch(), Parts.Text(branch, Face.MonoText, Theme.Dim)));
                flow.Children.Add(Fact(Parts.Symbol(spot.Copy ? Icon.Copy : Icon.Write, 12, Theme.Dim), Quiet(spot.Line)));
                if (draft.Uncommitted is { } changes) flow.Children.Add(Uncommitted(changes));
                return flow;
            });
        if (project is not null) yield return new("team", null, () => team);
        foreach (var warning in draft?.Warnings ?? []) yield return new("warning " + warning, null, () => Quiet(warning));
        foreach (var q in draft?.Quota ?? [])
        {
            var swapped = start.Swapped(q);
            yield return new("quota " + q.Agent, (q, swapped), () =>
            {
                var said = new Flow { Children = { Quiet(swapped ? q.SwappedLine : q.Line) } };
                if (q.Instead is not null) said.Children.Add(Parts.Link(swapped ? L.Text($"还是用 {q.Name}") : L.Text($"改用 {q.InsteadName}"), () => start.TurnSwap(q)));
                return said;
            });
        }
        foreach (var problem in draft?.Problems ?? []) yield return new("problem " + problem.Text, problem, () => FixLine.Of(store, problem));
    }

    private static FrameworkElement Fact(FrameworkElement mark, FrameworkElement said) => Parts.Row(6, 1, mark, said);

    private FrameworkElement Uncommitted(StartDraft.Changes changes)
    {
        FrameworkElement said = Quiet(changes.Line);
        if (changes.CanCarry)
        {
            var box = new CheckBox { Content = said, IsChecked = start.Carry, MinHeight = 0, Padding = new(6, 0, 0, 0) };
            box.Click += (_, _) => start.Carry = box.IsChecked == true;
            said = Parts.Named(box, changes.Line);
        }
        ToolTipService.SetToolTip(said, string.Join('\n', changes.Files));
        return said;
    }

    private static TextBlock Quiet(string text) => Parts.Text(text, Face.Note, Theme.Dim, wrap: true);
}
