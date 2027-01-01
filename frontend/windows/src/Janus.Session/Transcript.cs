using Janus.Base;
using Janus.Design;
using Janus.Platform;
using Janus.Review;
using Janus.State;
using Microsoft.UI.Dispatching;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Input;

namespace Janus.Session;

/// <summary>
/// A conversation, newest at the bottom. At the end it follows what arrives; once the person scrolled up it stays where they read, and a button takes them back.
/// Only the newest rows are made (`Conversation.Start`), and every one made is measured. A list that estimates the rows it did not make (`ItemsRepeater`) moves what
/// is read whenever an estimate was wrong, and ends the app with a layout cycle when it is scrolled while it lays out.
/// </summary>
// @project-doc docs/architecture/20261227-windows_app.md#windows_ui
public sealed partial class Transcript : View
{
    /// <summary>The width a conversation reads well at, in the middle of a wider window.</summary>
    internal const double Wide = 720;
    /// <summary>How near the end still counts as being there.</summary>
    private const double Slack = 24;
    /// <summary>The newest lines of what the agent thinks, at most this tall: the page moves by no more when it folds to one line.</summary>
    private const double Thinking = 56;

    private readonly RecordModel run;
    private readonly Conversation talk;
    private readonly RowPainter paint;
    private readonly KeyedPanel rows = new();
    private readonly MarkdownView writing;
    private readonly TextBlock thought = Parts.Text("", Face.Note, Theme.Dim, wrap: true);
    private readonly FrameworkElement working;
    /// <summary>What the running turn is at, while its own line is above what is in view.</summary>
    private readonly KeyedPanel going = new();
    private readonly ScrollViewer scroll;
    private readonly Grid page = new();
    /// <summary>Runs for a moment after each move of the person's hand: what moves the view meanwhile is theirs.</summary>
    private readonly DispatcherQueueTimer hand = DispatcherQueue.GetForCurrentThread().CreateTimer();
    private bool pressed;
    /// <summary>Whether the turn's own line is in view is looked at in a moment.</summary>
    private bool passing;
    private Button? back;
    /// <summary>The newest event of the conversation when the person left the end.</summary>
    private int seen;
    private int sent;
    private int jumped;
    /// <summary>Older rows were asked for while the view still moved.</summary>
    private bool older;

    public Transcript(RecordModel run, Conversation talk, ISystemEffects effects, SideWindows windows)
    {
        var documents = new Documents(run.Root, windows);
        (this.run, this.talk, sent, jumped) = (run, talk, talk.Sent, talk.Jump?.Times ?? 0);
        // It opens at the newest, whatever was held for who read further up the last time.
        talk.Release();
        var beside = documents.Links(run, this);
        paint = new(run, talk, effects, beside);
        writing = new(effects, beside: beside) { Margin = new(0, RowPainter.Space(Wire.Gap.Loose), 0, 0) };
        thought.FontStyle = Windows.UI.Text.FontStyle.Italic;
        // As tall as it is, and only its end in view.
        var tail = new Grid { MaxHeight = Thinking, Children = { new StackPanel { Children = { thought }, VerticalAlignment = VerticalAlignment.Bottom } } };
        working = Parts.Row(8, 1, new ProgressRing { Width = 14, Height = 14, MinWidth = 0, MinHeight = 0, Foreground = Theme.Dim, VerticalAlignment = VerticalAlignment.Top, Margin = new(0, 2, 0, 0) }, tail);
        working.Margin = new(0, RowPainter.Space(Wire.Gap.Block), 0, 0);
        working.MinHeight = 18;
        var column = Parts.Column(0, rows, writing, working, going);
        column.Padding = new(24, 22, 24, 14);
        scroll = new() { Content = Parts.Middle(column, Wide + 48), VerticalAnchorRatio = 0, HorizontalScrollMode = ScrollMode.Disabled, HorizontalScrollBarVisibility = ScrollBarVisibility.Disabled };
        page.Children.Add(scroll);
        Content = page;
        FollowHand();
        // Before the frame is drawn, so the view is never seen to lag behind the end.
        column.SizeChanged += (_, _) => { if (Following) ToEnd(); };
        scroll.SizeChanged += (_, _) => { if (Following) ToEnd(); };
        scroll.ViewChanged += (_, _) => Passed();
        column.SizeChanged += (_, _) => Passed();
        Watch(talk, Draw, nameof(Conversation.Rows));
        Watch(talk, DrawLive, nameof(Conversation.Rows), nameof(Conversation.Preview));
        Watch(talk, Bring, nameof(Conversation.Jump));
        Watch(talk, () => { if (sent != talk.Sent) Went(); }, nameof(Conversation.Sent));
    }

    /// <summary>At the end, and staying there as things arrive. Only the person's own hand leaves it.</summary>
    public bool Following { get; private set; } = true;

    /// <summary>How far the end is below what is in view.</summary>
    public double Below => scroll.ScrollableHeight - scroll.VerticalOffset;

    /// <summary>How far down the view is.</summary>
    public double Top => scroll.VerticalOffset;

    /// <summary>What the line at the end says the running turn is at; null without one.</summary>
    public string? Going => (going.Children.FirstOrDefault() as Panel)?.Children.FirstOrDefault() is Panel line ? string.Join(' ', line.Children.OfType<TextBlock>().Select(t => t.Text)) : null;

    /// <summary>How many rows are made.</summary>
    public int Made => rows.Children.Count;

    // MARK: Drawing

    private void Draw()
    {
        var start = talk.Start;
        var all = new List<Keyed>();
        if (talk.Loaded && talk.Rows.Count == 0) all.Add(new("empty", null, () => Parts.Text(L.Text("开跑后，对话和工具调用会实时出现在这里"), color: Theme.Faint)));
        if (start > 0) all.Add(new("earlier", (start, talk.Before), () => Earlier(start)));
        for (var i = start; i < talk.Rows.Count; i++) all.Add(paint.Of(talk.Rows[i], i == 0 ? null : talk.Rows[i - 1]));
        // The view's own anchoring does nothing at the very top: what moved is put back here.
        var held = Following ? null : rows.Children.OfType<FrameworkElement>().FirstOrDefault(r => r.CanBeScrollAnchor && Place(r) + r.ActualHeight > 0);
        // More of a turn's older work comes in where its link is: what is under that stays.
        if (held is not null && Under(held) is { } under) held = under;
        var was = held is null ? 0 : Place(held);
        rows.Show(all);
        // Of the newest batch the oldest rows go as others come. As tall as before, nothing says its size changed, and the view's anchoring has moved it up by what went.
        if (Following) ToEnd();
        if (held is not null && rows.Children.Contains(held))
        {
            scroll.UpdateLayout();
            var moved = Place(held) - was;
            if (Math.Abs(moved) > 0.5) scroll.ChangeView(null, scroll.VerticalOffset + moved, null, disableAnimation: true);
        }
        DrawBack();
    }

    /// <summary>The row under the link to a turn's older work, when that link is in view from <paramref name="first"/> on.</summary>
    private FrameworkElement? Under(FrameworkElement first)
    {
        var at = talk.Rows.Index().FirstOrDefault(r => r.Item is Wire.Row.Older && rows.Of($"{r.Item.Id}") is FrameworkElement link && Place(link) >= Place(first) && Place(link) < scroll.ViewportHeight);
        return at.Item is null || at.Index + 1 >= talk.Rows.Count ? null : rows.Of($"{talk.Rows[at.Index + 1].Id}") as FrameworkElement;
    }

    private double Place(FrameworkElement row) => row.TransformToVisual(scroll).TransformPoint(default).Y;

    /// <summary>What is written right now, or that the agent is at it, under the rows.</summary>
    private void DrawLive()
    {
        var (text, thinks) = talk.Preview is { } live ? (live.Text, live.Thought.Trim()) : ("", "");
        writing.Show(text);
        writing.Visibility = text.Length > 0 ? Visibility.Visible : Visibility.Collapsed;
        working.Visibility = talk.Session.Working ? Visibility.Visible : Visibility.Collapsed;
        thought.Text = text.Length > 0 ? "" : thinks;
        Passed();
    }

    /// <summary>Says at the end what the running turn is at once its own line went out of view at the top, and no more once that is back or the turn is over.
    /// The line makes the page taller, which moves the turn's own further out of view while the end is followed, and back into it when it goes: neither undoes the other.</summary>
    private void Passed()
    {
        if (passing) return;
        passing = true;
        // The view changes while the page is laid out, when it takes no other children: they change right after.
        DispatcherQueue.TryEnqueue(() =>
        {
            passing = false;
            var at = talk.Rows.Count - 1;
            while (at >= 0 && talk.Rows[at] is not Wire.Row.Head { Running: true }) at--;
            // At the detail level the line that the agent is at it always shows.
            var gone = at >= 0 && run.Replay is null && !talk.Session.Working
                && (at < talk.Start || (rows.Of($"{talk.Rows[at].Id}") is FrameworkElement own && Place(own) + own.ActualHeight < RowPainter.Space(Wire.Gap.Block)));
            going.Show(gone ? [paint.AtEnd((Wire.Row.Head)talk.Rows[at])] : []);
        });
    }

    private Button Earlier(int start)
    {
        var button = RowPainter.OlderLink(Math.Min(Conversation.Batch, start), talk.Before, () =>
        {
            // The view still moves from the wheel: rows put above it now would have it jump.
            if (hand.IsRunning) older = true;
            else talk.Earlier();
        });
        button.Margin = new(0, 0, 0, RowPainter.Space(Wire.Gap.Round));
        return button;
    }

    /// <summary>The way back to the newest, while the person reads further up.</summary>
    private void DrawBack()
    {
        if (back is not null) page.Children.Remove(back);
        back = null;
        if (Following) return;
        var words = talk.Newest > seen ? L.Text("有新消息") : L.Text("回到最新");
        back = Parts.Plain(words, ToNewest);
        back.Content = Parts.Line(6, Parts.Symbol(Icon.ArrowDown, 11), Parts.Text(words, Face.Note));
        (back.HorizontalAlignment, back.VerticalAlignment, back.Margin) = (HorizontalAlignment.Center, VerticalAlignment.Bottom, new(0, 0, 0, 10));
        ToolTipService.SetToolTip(back, L.Text("回到最新的消息，之后的新消息会继续显示在底部"));
        page.Children.Add(back);
    }

    // MARK: Moving

    /// <summary>Tells the person's hand from everything else that moves the view.</summary>
    private void FollowHand()
    {
        hand.Interval = TimeSpan.FromMilliseconds(250);
        hand.IsRepeating = false;
        hand.Tick += (_, _) => Rest();
        scroll.AddHandler(PointerWheelChangedEvent, new PointerEventHandler((_, _) => Moves()), true);
        scroll.AddHandler(KeyDownEvent, new KeyEventHandler((_, _) => Moves()), true);
        scroll.AddHandler(PointerPressedEvent, new PointerEventHandler((_, _) => { pressed = true; Moves(); }), true);
        PointerEventHandler up = (_, _) => pressed = false;
        scroll.AddHandler(PointerReleasedEvent, up, true);
        scroll.AddHandler(PointerCaptureLostEvent, up, true);
        scroll.DirectManipulationStarted += (_, _) => Moves();
        scroll.ViewChanged += (_, _) =>
        {
            if (!pressed && !hand.IsRunning) return;
            Lands(Below < Slack);
            // The swipe runs on. At the end it is the reply that moves the view, for as long as it is written.
            if (!Following) Moves();
        };
        Unloaded += (_, _) => { hand.Stop(); run.Scrolling = false; };
    }

    private void Moves()
    {
        run.Scrolling = true;
        hand.Stop();
        hand.Start();
    }

    private void Rest()
    {
        run.Scrolling = false;
        if (older) talk.Earlier();
        older = false;
    }

    private void Lands(bool atEnd)
    {
        if (atEnd == Following) return;
        Following = atEnd;
        seen = talk.Newest;
        // `ViewChanged` also comes while the page is laid out, when it takes no other children: they change right after.
        DispatcherQueue.TryEnqueue(() =>
        {
            // The rows made stay while the person reads; back at the end, only the newest batch.
            if (Following) talk.Release();
            else run.Hold(talk);
            DrawBack();
        });
    }

    /// <summary>To the end, following again.</summary>
    public void ToNewest()
    {
        Lands(atEnd: true);
        ToEnd();
    }

    /// <summary>The row asked for, near the top of the view, and no longer following unless that is the end.</summary>
    private void Bring()
    {
        if (talk.Jump is not var (id, times) || times == jumped) return;
        jumped = times;
        if (rows.Of($"{id}") is not FrameworkElement row) return;
        scroll.UpdateLayout();
        var to = Math.Clamp(scroll.VerticalOffset + Place(row) - Slack, 0, scroll.ScrollableHeight);
        Lands(scroll.ScrollableHeight - to < Slack);
        scroll.ChangeView(null, to, null, disableAnimation: true);
    }

    /// <summary>The person sent something: it is at the end.</summary>
    private void Went()
    {
        sent = talk.Sent;
        ToNewest();
    }

    private void ToEnd()
    {
        scroll.UpdateLayout();
        scroll.ChangeView(null, scroll.ScrollableHeight, null, disableAnimation: true);
    }
}
