using Janus.Base;
using Janus.Design;
using Janus.People;
using Janus.State;
using Janus.Wire;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;

namespace Janus.Solos;

/// <summary>A project's Loops: the day of each as a line of the timeline, and under it the one picked: what it watches, who does, when, who gets what it finds, what can be
/// done to it, and what it did.</summary>
public sealed partial class LoopsPage : View
{
    private readonly AppStores stores;
    private readonly string id;
    private readonly KeyedPanel page = new(), detail = new(), log = new();
    private readonly Columns columns = new() { Side = 336, LeastMain = 380, Between = 40, Margin = new(0, 26, 0, 0) };

    private AppStore Store => stores.Root;
    private LoopsStore Loops => stores.Loops;

    public LoopsPage(AppStores stores, string id)
    {
        (this.stores, this.id) = (stores, id);
        columns.Children.Add(detail);
        columns.Children.Add(log);
        var project = Store.Project(id)?.Name ?? L.Text("项目");
        Content = Parts.Page(L.Text("值班"), page, Parts.Plain(L.Text("新建值班"), () => Store.Show(new LoopSheet(id))), 1040, Parts.Crumb(project, () => Store.Open(new Screen.Project(id))));
        Watch(Loops, Draw);
        // Its times are written against now.
        _ = Loops.Load();
        Unloaded += (_, _) => { if (!IsLoaded) Loops.CloseLog(); };
        Loaded += (_, _) => Follow();
    }

    private void Follow()
    {
        if (Loops.Shown(id) is { } shown) _ = Loops.Follow(shown.Id);
    }

    private string? followed;

    private void Draw()
    {
        Many<Loop> all = [.. Loops.Of(id)];
        var title = new Keyed("title", null, () => Parts.Heading(Parts.Text(L.Text("值班"), Face.Display)));
        if (Loops.Shown(id) is not { } shown)
        {
            page.Show([title, new("none", null, () => Gap(8, Parts.Text(L.Text("让一个人按时间来看一眼，有事再派出去。"), color: Theme.Dim, wrap: true)))]);
            return;
        }
        page.Show([title, new("days", (all, shown.Id), () => Gap(18, new LoopDays(Store, all, shown.Id, l => Loops.Picked = l.Id))),
            new("legend", Legend(all), () => Gap(4, Parts.Text(Legend(all), Face.Note, Theme.Faint, wrap: true))), new("columns", null, () => columns)]);
        detail.Show([new("loop", shown, () => Detail(shown))]);
        log.Show(Record(shown));
        if (followed == shown.Id) return;
        followed = shown.Id;
        if (IsLoaded) Follow();
    }

    private static Border Gap(double over, UIElement what) => new() { Child = what, Margin = new(0, over, 0, 0) };

    /// <summary>How to read the timeline; what stands for one that failed only when there is one.</summary>
    private static string Legend(Many<Loop> all)
    {
        var marks = L.Text("前后 12 小时。竖线是现在，空心方块是看过没事，实心是派出了活，圆圈是还没到。");
        return all.Any(l => l.Day.Past.Any(w => w.State == WakeState.Failed)) ? L.Text($"{marks}橙色的那次没看成。") : marks;
    }

    private StackPanel Detail(Loop loop)
    {
        var prompt = Parts.Text(loop.Prompt, wrap: true);
        (prompt.IsTextSelectionEnabled, prompt.Margin) = (true, new(0, 6, 0, 0));
        var facts = Parts.Facts(
            (L.Text("谁来值班"), Who([loop.Person], loop.ByName)), (L.Text("什么时候"), Parts.Text(loop.When, wrap: true)),
            (L.Text("发现要改的"), Who(loop.To is { } to ? Store.People(to) : [], loop.Gives)), (L.Text("另外"), loop.Asked is { } asked ? Parts.Text(asked, wrap: true) : null));
        facts.Margin = new(0, 14, 0, 14);
        var look = Parts.Primary(L.Text("现在看一次"), () => _ = Loops.Wake(loop));
        look.IsEnabled = loop.CanWake;
        var held = new Border { Child = look, Background = Theme.Clear };
        ToolTipService.SetToolTip(held, loop.CanWake ? L.Text("不等时间到，现在就去看一次") : L.Text("它正在看"));
        var pause = loop.Paused ? Parts.Plain(L.Text("继续"), () => _ = Loops.Resume(loop)) : Parts.Plain(L.Text("暂停"), () => _ = Loops.Pause(loop));
        if (!loop.Paused) ToolTipService.SetToolTip(pause, L.Text("先不按时间来；暂停时仍可以叫它看一次"));
        var can = new Flow
        {
            Children =
            {
                held, Parts.Plain(L.Text("和它说话"), () => Store.Open(new Screen.Record(loop.Solo, Owner.Solo))), pause, Parts.Plain(L.Text("修改"), () => Store.Show(new LoopSheet(id, loop))),
                Parts.Plain(L.Text("删除…"), () => _ = Loops.Delete(loop)),
            },
        };
        return Parts.Column(0, Lines.Title(loop.Title, action: Parts.Tag(loop.Pill.Text, loop.Pill.Tone)), prompt, facts,
            loop.WatchesFiles ? null : new Border { Child = Parts.Text(L.Text("这里不是 Git 仓库，它改了什么 Janus 看不出来，也没法提醒你。"), color: Theme.Dim, wrap: true), Margin = new(0, 0, 0, 12) }, can);
    }

    private Grid Who(IReadOnlyList<Person> people, string words) => Parts.Row(8, 1, people.Count == 0 ? null : new Avatars(Store, people, 20), Parts.Text(words, wrap: true));

    /// <summary>What the Loop picked did, wake by wake, each opening what it handed out.</summary>
    private IEnumerable<Keyed> Record(Loop loop)
    {
        yield return new("title", null, () => Lines.Title(L.Text("记录")));
        if (Loops.Log is not { } read || read.Loop != loop.Id)
        {
            yield return new("reading", null, () => Parts.Reading());
            yield break;
        }
        if (read.Wakes.Count == 0) yield return new("none", null, () => Parts.Empty(L.Text("还没看过。")));
        foreach (var (wake, i) in read.Wakes.Select((w, i) => (w, i))) yield return new($"wake {read.Wakes.Count - i}", wake, () => Row(wake));
        if (read.More) yield return new("more", null, () => Lines.Line(null, Parts.Text(L.Text("更早的"), color: Theme.Dim), label: L.Text("更早的"), click: () => _ = Loops.Earlier()));
    }

    private FrameworkElement Row(LoopWake wake)
    {
        void Open(LoopWake.Out to) => Store.Open(new Screen.Record(to.Id, to.Owner));
        if (wake.Dispatched is [var only])
        {
            var line = Lines.Line(null, Lines.Two(wake.Said, L.Text($"{wake.Time}，打开派出的活")), label: wake.Said, click: () => Open(only));
            ToolTipService.SetToolTip(line, only.Title);
            return line;
        }
        var said = Lines.Two(wake.Said, wake.Time);
        foreach (var to in wake.Dispatched) said.Children.Add(Parts.Link(to.Title, () => Open(to)));
        return Lines.Line(null, said);
    }
}
