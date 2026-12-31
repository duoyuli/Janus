using Janus.Base;
using Janus.Design;
using Janus.State;
using Janus.Wire;
using Microsoft.UI.Dispatching;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Controls;

namespace Janus.Steward;

/// <summary>The conversation with the steward: what was said by day, the goals it drafted and the routines it proposed, what it is at now or why it stopped, and the box to write in. An answer takes as long as its work; the box stays open
/// meanwhile, and what is sent then goes into that work.</summary>
internal sealed partial class StewardTalk : View
{
    private const double Wide = 720;
    /// <summary>How near the end still counts as being there.</summary>
    private const double Slack = 24;

    private readonly StewardStore store;
    private readonly StewardMessages paint;
    private readonly KeyedPanel rows = new() { Spacing = 18 }, left = new();
    private readonly Flow examples = new();
    private readonly ScrollViewer scroll;
    private readonly Composer composer;
    private readonly Button send;
    private int messages, written;
    /// <summary>The newest is in view, and stays so as the page grows.</summary>
    private bool atEnd = true;
    /// <summary>How tall the page was, and the room for it, when the view was last put or moved: a move while these change is the layout's, not the person's.</summary>
    private (double Page, double Room) laid;

    public StewardTalk(StewardStore store, Beside beside)
    {
        (this.store, written) = (store, store.Written);
        paint = new(store, beside);
        var column = Parts.Column(0, rows);
        column.Padding = new(24, 22, 24, 14);
        scroll = new() { Content = Parts.Middle(column, Wide + 48), HorizontalScrollMode = ScrollMode.Disabled, HorizontalScrollBarVisibility = ScrollBarVisibility.Disabled };
        Parts.Named(scroll, L.Text("对话"));
        column.SizeChanged += (_, _) => Settle();
        scroll.SizeChanged += (_, _) => Settle();
        scroll.ViewChanged += (_, _) => { if (laid == (scroll.ExtentHeight, scroll.ViewportHeight)) atEnd = scroll.ScrollableHeight - scroll.VerticalOffset < Slack; };

        foreach (var example in new[] { L.Text("这周我答应过谁什么？"), L.Text("有什么在等我处理？"), L.Text("记一下：周五下午不安排会"), L.Text("以后每周五帮我写一份周报草稿") })
            examples.Children.Add(Parts.Plain(example, () => store.Write(example)));
        send = Parts.Primary(L.Text("发送"), Send);
        composer = new(Parts.Row(8, 1, left, null, send), 42, store.Root.Services.Effects, t => store.Draft = t, images => store.Images = images, Send, () => store.Root.Services.SendKey) { Hint = L.Text("问它知道的事，或说一件要做的事") };
        var under = Parts.Column(8, examples, composer);
        (under.MaxWidth, under.Padding) = (Wide + 48, new(8, 6, 8, 14));
        Grid.SetRow(under, 1);
        Content = new Grid { RowDefinitions = { new(), new() { Height = GridLength.Auto } }, Children = { scroll, under } };
        Watch(store, Draw, nameof(StewardStore.Read), nameof(StewardStore.Declined));
        Watch(store, DrawDraft, nameof(StewardStore.Draft), nameof(StewardStore.Images), nameof(StewardStore.Read));
        Watch(store, () =>
        {
            if (written == store.Written) return;
            written = store.Written;
            // Once the page has it on screen again: a panel over it steps aside for this, and what is not shown takes no keyboard.
            DispatcherQueue.TryEnqueue(DispatcherQueuePriority.Low, () =>
            {
                UpdateLayout();
                composer.TakeFocus();
            });
        }, nameof(StewardStore.Written));
        // A draft the person was taken to comes into view, wherever it is.
        Watch(store, () => { if (store.Sought is not null) atEnd = false; }, nameof(StewardStore.Sought));
        composer.Loaded += (_, _) => composer.TakeFocus();
    }

    private void Send() => _ = store.Send();

    private void Draw()
    {
        if (store.View is not { } view) return;
        // Something said, by either: it is at the end.
        var said = view.Messages.Count + view.Handoffs.Drafts.Count + view.Routines.Proposals.Count;
        if (messages != said) atEnd = true;
        messages = said;
        rows.Show(Rows(view));
        examples.Visibility = view.Messages.Count == 0 ? Visibility.Visible : Visibility.Collapsed;
        var working = view.Working is not null;
        left.Show(view.Messages.Count == 0 ? [] : [new("clear", working, () => Clear(working))]);
    }

    private void DrawDraft()
    {
        composer.Show(store.Draft);
        composer.Images = store.Images;
        composer.Takes = store.View?.Talkable == true;
        send.IsEnabled = composer.Takes && !store.Empty;
    }

    private IEnumerable<Keyed> Rows(StewardView view)
    {
        var day = "";
        // Set up, and nowhere to read yet: that comes before the first thing said.
        if (view.Messages.Count == 0 && view.Setup.Step == StewardStep.Sources) yield return new("no sources", null, NoSources);
        foreach (var m in view.Messages)
        {
            if (m.Day != day) yield return new("day " + m.Id, day = m.Day, () => Across(m.Day));
            foreach (var row in paint.Rows(m, view)) yield return row;
        }
        foreach (var d in view.Handoffs.Drafts) yield return new("draft " + d.Id, null, () => new DraftCard(store, d));
        foreach (var (id, title) in store.Declined) yield return new("declined " + id, title, () => Declined(id, title));
        foreach (var p in view.Routines.Proposals) yield return RoutineParts.Proposal(store, p);
        if (view.Working is { } work)
            yield return new("working", work, () => Parts.Line(8, StewardParts.Face(), Parts.Ticking(() => work.Line(Format.NowMs()), Face.Note, Theme.Dim), new ProgressRing { Width = 14, Height = 14, MinWidth = 0, MinHeight = 0 }));
        else if (view.Failure is { } failure) yield return new("failure", failure, () => ProblemView.Note(failure, store.Root));
    }

    /// <summary>A draft the person let go, where it was: it can still be asked for.</summary>
    private Grid Declined(string id, string title)
    {
        Button again = null!;
        again = Parts.Link(L.Text("还是要做"), () => _ = StewardParts.Once(again, () => store.Reopen(id)));
        var line = Parts.Row(4, 0, Parts.Text($"{L.Text($"没有派出「{title}」")} ·", Face.Note, Theme.Faint), again);
        line.HorizontalAlignment = HorizontalAlignment.Left;
        return line;
    }

    private StackPanel NoSources()
    {
        var open = Parts.Primary(L.Text("去打开"), () => store.Tab = StewardTab.Sources);
        open.HorizontalAlignment = HorizontalAlignment.Left;
        return Parts.Column(10, Lines.Two(L.Text("还没有信息源"), L.Text("打开几个它能读的地方：Agent 会话、文件夹、GitHub 或邮箱。")), open);
    }

    /// <summary>A new subject is when to start afresh: beside where the next thing is written.</summary>
    private Button Clear(bool working)
    {
        var clear = Parts.Link(L.Text("清空对话"), () => _ = store.Clear());
        (clear.IsEnabled, clear.VerticalAlignment) = (!working, VerticalAlignment.Center);
        var help = working ? L.Text("它正在做事，做完才能清空") : L.Text("聊完一件事、要换个话题时用：之后问它时不再带上前面的对话，它记下的都留着");
        AutomationProperties.SetHelpText(clear, help);
        ToolTipService.SetToolTip(clear, help);
        return clear;
    }

    private static Grid Across(string day)
    {
        static Border Rule() => new() { Height = 1, Background = Theme.Line2, VerticalAlignment = VerticalAlignment.Center };
        var across = Parts.Row(12, 0, Rule(), Parts.Text(day, Face.Note, Theme.Dim), Rule());
        across.ColumnDefinitions[2].Width = new(1, GridUnitType.Star);
        return across;
    }

    private void Settle()
    {
        if (atEnd)
        {
            scroll.UpdateLayout();
            scroll.ChangeView(null, scroll.ScrollableHeight, null, disableAnimation: true);
        }
        laid = (scroll.ExtentHeight, scroll.ViewportHeight);
    }
}
