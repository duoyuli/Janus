using Janus.Base;
using Janus.Design;
using Janus.People;
using Janus.State;
using Janus.Wire;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Controls;

namespace Janus.Solos;

/// <summary>A project's memory: who tidies it and from what, and every memory, to search, change, add to the shared context or delete; under them the ones a consolidation took out, to
/// bring back.</summary>
public sealed partial class MemoryPage : View
{
    private readonly AppStores stores;
    private readonly string id;
    private readonly KeyedPanel page = new(), tidying = new() { Margin = new(0, 18, 0, 0) }, list = new() { Margin = new(0, 22, 0, 0) }, start = new() { VerticalAlignment = VerticalAlignment.Center };

    private AppStore Store => stores.Root;
    private MemoryStore Memory => stores.Memory;

    public MemoryPage(AppStores stores, string id)
    {
        (this.stores, this.id) = (stores, id);
        var project = Store.Project(id)?.Name ?? L.Text("项目");
        Content = Parts.Page(L.Text("项目记忆"), page, start, 820, Parts.Crumb(project, () => Store.Open(new Screen.Project(id))));
        Watch(Memory, Draw);
        Watch(Store, Draw, nameof(AppStore.Setup));
        _ = Memory.Load(id);
        Unloaded += (_, _) => { if (!IsLoaded) Memory.Filter = MemoryFilter.Everything; };
    }

    private static string[] How() =>
    [
        L.Text("在这个项目里做事的人记下以后还用得上的事：怎么跑测试、踩过的坑、为什么这样做、你提过的要求。每条写着谁在哪件事里记的，依据哪些文件。"),
        L.Text("它不会塞进每次开工的说明里。做事的人要用时按关键词查，用之前先核对；和共享资料冲突时，以共享资料为准。"),
        L.Text("依据的文件变了或没了、很久没人用过的，标成需要核对，下次整理时先看它们。"),
        L.Text("做完 5 个任务、离上次又过了一天，就自动整理一次。整理改了什么可以逐条看、整次撤销，删掉的 30 天内能恢复。"),
        L.Text("从提交记录里学时，只读每次提交的说明、日期和改了哪些文件，不读代码改动和作者。"),
    ];

    private void Draw()
    {
        var reading = Memory.Reading(id);
        IEnumerable<Keyed> head =
        [
            new("title", null, () => Parts.Line(8, Parts.Heading(Parts.Text(L.Text("项目记忆"), Face.Display)), Parts.HowItWorks(L.Text("项目记忆"), How()))),
            new("about", null, () => Over(8, Parts.Text(L.Text("在这里做事时记下来的事。谁来做，要用时都查得到。"), color: Theme.Dim, wrap: true))),
        ];
        if (reading.Value is not { } memory)
        {
            start.Show([]);
            page.Show([.. head, new("reading", reading, () => Over(18, Parts.Loaded(reading, Store, () => Memory.Load(id), _ => new Grid())))]);
            return;
        }
        start.Show(memory.Running is not null ? [] : [new("start", memory.CanStart, () => Start(memory.CanStart))]);
        page.Show([.. head, new("tidying", null, () => tidying), new("list", null, () => list)]);
        if (Store.Project(id) is { } project) tidying.Show(Tidying(project, memory));
        list.Show(List(memory));
    }

    private static Border Over(double room, UIElement what) => new() { Child = what, Margin = new(0, room, 0, 0) };

    private Border Start(bool can)
    {
        var start = Parts.Plain(L.Text("现在整理"), () => _ = Memory.Consolidate(id));
        start.IsEnabled = can;
        var why = can ? L.Text("补上漏记的，合并重复的，改正过时的，删掉没用的") : L.Text("上次整理以来没有新的事可以整理");
        AutomationProperties.SetHelpText(start, why);
        // A button that takes no click shows no tip: what it is in does.
        var held = new Border { Child = start, Background = Theme.Clear };
        ToolTipService.SetToolTip(held, why);
        return held;
    }

    // MARK: How it is kept in order

    /// <summary>Who does it, whether from the commits too, and the consolidation at work or the last one.</summary>
    private IEnumerable<Keyed> Tidying(Project project, ProjectMemory memory)
    {
        yield return new("line", null, () => new Border { Height = 1, Background = Theme.Line });
        yield return new("keeper", project.Keeper, () => Parts.Setting(L.Text("由谁整理"), L.Text("隔一阵把重复的合并、过时的改掉"), new WhoField(Store, L.Text("由谁整理"), project.Keeper is { } one ? new Who.Single(one) : null,
            who => _ = Store.ChangeProject(id, "keeper", (who as Who.Single)?.One.Json ?? Json.Null), teams: false, none: new(L.Text("跟着默认交给的人"), L.Text("团队时是负责人")))));
        if (memory.Repository)
            yield return new("commits", project.ReadCommits, () => Parts.Setting(L.Text("从提交记录里学"), L.Text("整理时也读这个仓库新的提交"),
                new Switch(L.Text("从提交记录里学"), project.ReadCommits, on => _ = Store.ChangeProject(id, "readCommits", on))));
        if (memory.Running is { } running)
            yield return new("running", running, () => Parts.Setting(L.Text("正在整理"), L.Text("好了会出现在收件箱里"), Parts.Plain(L.Text("打开看看"), () => Open(running))));
        else if (memory.Last is { } last)
            yield return new("last", last, () =>
            {
                var look = Parts.Plain(L.Text("看改了什么"), () => Open(last.Solo));
                ToolTipService.SetToolTip(look, L.Text("逐条看，也能整次撤销"));
                return Parts.Setting(last.Said, Format.When(last.At, Format.NowMs()), look);
            });
    }

    private void Open(string solo) => Store.Open(new Screen.Record(solo, Owner.Solo));

    // MARK: What is remembered

    /// <summary>By kind and by words, and the ones a consolidation took out.</summary>
    private IEnumerable<Keyed> List(ProjectMemory memory)
    {
        if (memory.All.Count == 0)
            yield return new("none", null, () => Parts.Text(L.Text("还没有记忆。做事时记下的，和整理时从做完的任务里补上的，会出现在这里。"), color: Theme.Dim, wrap: true));
        else
        {
            var parts = Memory.Filter.Parts(memory);
            yield return new("filter", null, () => Filter());
            which.Show([new("which", (parts, Memory.Filter.In), () => new Segmented<MemoryFilter.Part>(L.Text("看哪一类"), parts, Memory.Filter.In, part => Memory.Filter = Memory.Filter with { In = part }))]);
            var listed = Memory.Filter.Listed(memory);
            foreach (var m in listed) yield return new("memory " + m.Id, m, () => Row(m));
            if (listed.Count == 0) yield return new("no such", null, () => Parts.Empty(L.Text("没有这样的记忆。")));
        }
        if (memory.TakenOut.Count == 0) yield break;
        yield return new("out", null, () => Over(26, Parts.Column(0, Lines.Title(L.Text("整理删掉的")), Parts.Text(L.Text("留 30 天，之后找不回来。"), Face.Note, Theme.Faint, wrap: true))));
        foreach (var m in memory.TakenOut)
            yield return new("out " + m.Id, m, () =>
            {
                var back = Parts.Link(L.Text("恢复"), () => _ = Memory.Restore(m));
                ToolTipService.SetToolTip(back, m.TakenOut.Until);
                AutomationProperties.SetHelpText(back, $"{m.Title}\n{m.TakenOut.Until}");
                return Lines.Line(null, Lines.Two(m.Title, m.TakenOut.Said), back);
            });
    }

    private readonly KeyedPanel which = new();

    private Flow Filter()
    {
        var find = new TextField(L.Text("找记忆"), Memory.Filter.Query, text => Memory.Filter = Memory.Filter with { Query = text }, L.Text("找记忆")) { Width = 180 };
        return new() { Across = 10, Margin = new(0, 0, 0, 8), Children = { which, find } };
    }

    /// <summary>One memory: its kind, what it says, where it comes from, and what can be done to it.</summary>
    private FrameworkElement Row(Memory m)
    {
        Button Can(string label, Action act, string? tip = null)
        {
            var button = Parts.Link(label, act);
            AutomationProperties.SetHelpText(button, m.Title);
            if (tip is not null) ToolTipService.SetToolTip(button, tip);
            return button;
        }
        var title = new Flow { Children = { Parts.Text(m.Title, wrap: true) } };
        if (m.Attention is { } why) title.Children.Add(Parts.Tag(why));
        var said = Parts.Column(2, title, Parts.Text(m.Hook, Face.Note, Theme.Dim, wrap: true), From(m));
        var can = Parts.Line(4, Can(L.Text("修改"), () => Store.Show(new MemorySheet(m))),
            Can(L.Text("加进共享资料"), () => _ = Memory.AddToSharedContext(m), L.Text("作为一行加进共享资料，保存后每个人做事都按它来")), Can(L.Text("删除"), () => _ = Memory.Delete(m)));
        var kind = Parts.Tag(m.Kind);
        foreach (var part in new FrameworkElement[] { kind, said, can }) part.VerticalAlignment = VerticalAlignment.Top;
        var line = Lines.Line(kind, said, can);
        ToolTipService.SetToolTip(said, string.Join('\n', m.Facts.Prepend(m.Source)));
        return line;
    }

    /// <summary>How sure it is, the piece of work it was written in, to open, and the files it rests on.</summary>
    private Grid From(Memory m)
    {
        var files = m.Files.Count == 0 ? null : Parts.Text(string.Join("  ", m.Files), Face.MonoText, Theme.Faint);
        if (m.Record is not { } record) return Parts.Row(8, 1, Parts.Text(L.Text($"{m.Basis}，{m.Writer}"), Face.Note, Theme.Faint), files);
        var open = Parts.Link(record.Title, () => Store.Open(new Screen.Record(record.Id, record.Owner)));
        open.MaxWidth = 260;
        return Parts.Row(4, 2, Parts.Text(L.Text($"{m.Basis}，来自"), Face.Note, Theme.Faint), open, files);
    }
}
