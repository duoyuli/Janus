using Janus.Base;
using Janus.Design;
using Janus.People;
using Janus.State;
using Janus.Wire;
using Microsoft.UI.Dispatching;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Automation.Peers;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Media;
using Microsoft.UI.Xaml.Shapes;
using Control = Microsoft.UI.Xaml.Controls.Control;

namespace Janus.Runs;

/// <summary>
/// Who worked on what, when, over the conversation: a row for each person with their stretches of work in their color, a line down from the lead at each hand-out, the present
/// across them all, and the time over it. Folded, everyone's stretches are drawn small on the one line that stays.
/// </summary>
public sealed partial class TimelineView : View
{
    private const string FoldedKey = "janus.timelineFolded";
    private const double Names = 140, RowHeight = 28, Head = 22, Most = 220;

    /// <summary>One way the present is drawn on: a stretch that goes on, or the line across.</summary>
    private readonly List<Action<double>> moving = [];
    private readonly Dictionary<string, (object? Content, FrameworkElement Element)> there = [];
    private readonly RecordModel run;
    private readonly SidePanel panel;
    private readonly KeyedPanel names = new() { Width = Names };
    private readonly Canvas lanes = new() { Background = Theme.Clear };
    private readonly DispatcherQueueTimer clock = DispatcherQueue.GetForCurrentThread().CreateTimer();
    private readonly ScrollViewer scroll;

    /// <param name="ownWork">A stretch of the lead's own work was picked: when it began.</param>
    public TimelineView(RecordModel run, SidePanel panel, Action<double> ownWork)
    {
        (this.run, this.panel, OwnWork) = (run, panel, ownWork);
        var line = Parts.Row(0, 1, names, lanes);
        line.Padding = new(14, 6, 14, 6);
        scroll = new() { Content = line, MaxHeight = Most, HorizontalScrollMode = ScrollMode.Disabled, HorizontalScrollBarVisibility = ScrollBarVisibility.Disabled };
        Content = new Border { Child = scroll, BorderBrush = Theme.Line, BorderThickness = new(0, 0, 0, 1) };
        Parts.Named(this, L.Text("谁在什么时候做什么"));
        clock.Interval = TimeSpan.FromSeconds(1);
        clock.Tick += (_, _) => Move();
        Loaded += (_, _) => clock.Start();
        Unloaded += (_, _) => { if (!IsLoaded) clock.Stop(); };
        lanes.SizeChanged += (_, _) => Draw();
        lanes.Tapped += (_, _) => { if (Folded) Turn(); };
        Watch(run, Draw, nameof(RecordModel.View));
        Watch(panel, Draw, nameof(SidePanel.Open));
    }

    private Action<double> OwnWork { get; }

    /// <summary>Folded for every task, until opened again.</summary>
    public bool Folded => run.Root.Services.Defaults.Bool(FoldedKey);

    private void Turn()
    {
        run.Root.Services.Defaults.Set(FoldedKey, !Folded);
        Draw();
    }

    private void Draw()
    {
        var line = TeamView.Of(run.View).Timeline;
        Visibility = line is null ? Visibility.Collapsed : Visibility.Visible;
        if (line is null) return;
        AutomationProperties.SetItemStatus(this, line.Line);
        var folded = Folded;
        names.Show([new("fold", folded, () => FoldButton(folded)), .. folded ? [] : line.Tracks.Select(t => new Keyed(t.Member, (t.Name, run.Who(t.Member)), () => NameOf(t)))]);
        lanes.Height = Head + (folded ? 0 : line.Tracks.Count * RowHeight);
        if (lanes.ActualWidth <= 0) return;
        moving.Clear();
        var drawn = new HashSet<string>();
        if (folded) Small(line, new(line, lanes.ActualWidth), drawn);
        else Whole(line, new(line, lanes.ActualWidth), drawn);
        foreach (var gone in there.Keys.Except(drawn).ToList())
        {
            lanes.Children.Remove(there[gone].Element);
            there.Remove(gone);
        }
        lanes.Clip = new() { Rect = new(0, 0, lanes.ActualWidth, lanes.Height) };
        Move();
    }

    private void Move()
    {
        var now = Format.NowMs();
        foreach (var part in moving) part(now);
    }

    private Button FoldButton(bool folded)
    {
        var words = Parts.Row(6, 1, Parts.Symbol(folded ? Icon.ChevronRight : Icon.ChevronDown, 9, Theme.Faint), Parts.Text(L.Text("时间线"), Face.Note, Theme.Dim));
        var button = Parts.Bare(words, folded ? L.Text("展开时间线") : L.Text("收起时间线"), Turn);
        (button.Height, button.Width, button.BorderThickness, button.HorizontalAlignment) = (Head, Names - 10, new(0), HorizontalAlignment.Left);
        return button;
    }

    private Button NameOf(Timeline.Track track)
    {
        var button = Parts.Bare(Parts.Row(8, 1, new Avatar(run.Root, run.Who(track.Member), 18), Parts.Text(track.Name, Face.Note)), track.Name, () => panel.Show(new PanelTab.Member(track.Member)));
        (button.Height, button.Width, button.BorderThickness, button.HorizontalAlignment) = (RowHeight, Names - 10, new(0), HorizontalAlignment.Left);
        return button;
    }

    // MARK: The lanes

    /// <summary>What <paramref name="key"/> is drawn with, made anew only when <paramref name="content"/> changed: one the person is on keeps the focus while time moves it.</summary>
    private FrameworkElement Put(HashSet<string> drawn, string key, object? content, double x, double y, double width, double height, int over, Func<FrameworkElement> make)
    {
        drawn.Add(key);
        if (!there.TryGetValue(key, out var part) || !Equals(part.Content, content))
        {
            var focused = part.Element is Control { FocusState: not FocusState.Unfocused };
            if (part.Element is not null) lanes.Children.Remove(part.Element);
            part = (content, make());
            there[key] = part;
            lanes.Children.Add(part.Element);
            if (focused && part.Element is Control control) control.Focus(FocusState.Programmatic);
        }
        Canvas.SetLeft(part.Element, x);
        Canvas.SetTop(part.Element, y);
        Canvas.SetZIndex(part.Element, over);
        (part.Element.Width, part.Element.Height) = (Math.Max(0, width), height);
        return part.Element;
    }

    private static Rectangle Ground(Brush brush, double opacity = 1) => new() { Fill = brush, Opacity = opacity, IsHitTestVisible = false };

    private void Whole(Timeline line, Lanes at, HashSet<string> drawn)
    {
        var deep = line.Tracks.Count * RowHeight;
        foreach (var (label, i) in at.Labels().Select((l, i) => (l, i)))
            Put(drawn, $"label {i}", label.Text, label.X, 2, label.Width, 18, 0, () => Words(label.Text));
        foreach (var (gap, i) in line.Gaps.Select((g, i) => (g, i)))
            Put(drawn, $"gap {i}", gap.Label, at.X(gap.From), Head, at.X(gap.To) - at.X(gap.From), deep, 0, () => Said(new Rectangle { Fill = Theme.Up2 }, gap.Label));
        var picked = panel.Open is PanelTab.Subtask(var id) ? Lanes.Newest(line, id) : null;
        for (var r = 0; r < line.Tracks.Count; r++)
        {
            var track = line.Tracks[r];
            var (hue, top) = (run.Who(track.Member).Hue, Head + r * RowHeight);
            Put(drawn, $"lane {r}", null, 0, top + RowHeight / 2, lanes.ActualWidth, 1, 1, () => Ground(Theme.Line));
            foreach (var block in Lanes.Blocks(track))
            {
                var (from, on) = (at.Begin(block.Of.From, 4), picked == (track.Member, block.Index));
                double Wide(double now) => Math.Max(4, (block.Of.To is { } to ? at.X(to) : at.Present(now) ?? at.X(line.To)) - from - 2);
                var part = Put(drawn, $"{track.Member}#{block.Index}", (block.Of.Subtask, block.Of.Title, block.Of.State, block.Of.Pill, hue, on), from, top + 4, Wide(0), RowHeight - 8, 2,
                    () => Block(block.Of, hue, on));
                ((Control)part).TabIndex = (r + 1) * 1000 + block.Index;
                if (block.Of.To is null) moving.Add(now => part.Width = Wide(now));
                if (!block.HandedOut || r == 0) continue;
                Put(drawn, $"hand {track.Member}#{block.Index}", hue, from - 2, Head + RowHeight / 2, 5, r * RowHeight - 8 + 5, 3, () => HandedOut(hue));
            }
        }
        Put(drawn, "edge", null, 0, Head, 1, deep, 1, () => Ground(Theme.Line));
        Now(at, Head, deep, drawn);
    }

    private void Now(Lanes at, double top, double deep, HashSet<string> drawn)
    {
        if (at.Present(0) is null) return;
        var now = Put(drawn, "now", null, 0, top, 1, deep, 4, () => Ground(Theme.Accent));
        moving.Add(ms => Canvas.SetLeft(now, Math.Min(at.Present(ms) ?? 0, lanes.ActualWidth - 1)));
    }

    /// <summary>Everyone's stretches on the one line that is left, each person's at their own height.</summary>
    private void Small(Timeline line, Lanes at, HashSet<string> drawn)
    {
        foreach (var (gap, i) in line.Gaps.Select((g, i) => (g, i))) Put(drawn, $"small gap {i}", null, at.X(gap.From), 0, at.X(gap.To) - at.X(gap.From), Head, 0, () => Ground(Theme.Up2));
        var step = Math.Min((Head - 4) / Math.Max(line.Tracks.Count, 1), 5);
        var top = (Head - step * line.Tracks.Count) / 2;
        for (var r = 0; r < line.Tracks.Count; r++)
        {
            var hue = run.Who(line.Tracks[r].Member).Hue;
            foreach (var block in Lanes.Blocks(line.Tracks[r]))
            {
                var from = at.Begin(block.Of.From, 3);
                double Wide(double now) => Math.Max(3, (block.Of.To is { } to ? at.X(to) : at.Present(now) ?? at.X(line.To)) - from - 1);
                var asks = Asks(block.Of);
                var waits = block.Of.State == Timeline.States.Waiting;
                var part = Put(drawn, $"small {line.Tracks[r].Member}#{block.Index}", (asks, waits, hue), from, top + r * step, Wide(0), Math.Max(1.5, step - 1), 1,
                    () => Ground(asks ? Theme.You : hue.Brush(), asks ? 1 : waits ? 0.35 : 0.8));
                if (block.Of.To is null) moving.Add(now => part.Width = Wide(now));
            }
        }
        Now(at, 0, Head, drawn);
    }

    /// <summary>It waits on the person, not on the lead or a free seat.</summary>
    private static bool Asks(Timeline.Segment segment) => segment.State == Timeline.States.Waiting && segment.Pill.Tone is Tone.Amber or Tone.Red;

    private static TextBlock Words(string label)
    {
        var words = Parts.Text(label, Face.Fine, Theme.Faint);
        (words.TextAlignment, words.IsHitTestVisible, words.TextTrimming) = (TextAlignment.Center, false, TextTrimming.None);
        return words;
    }

    private static T Said<T>(T element, string words) where T : DependencyObject
    {
        ToolTipService.SetToolTip(element, words);
        return element;
    }

    private Button Block(Timeline.Segment segment, Hue hue, bool picked)
    {
        var asks = Asks(segment);
        var waits = segment.State == Timeline.States.Waiting;
        var cut = segment.State is Timeline.States.Failed or Timeline.States.Interrupted;
        var ground = Ground(asks ? Theme.You : hue.Brush(), (picked ? 0.44 : 0.26) * (asks ? 0.7 : waits ? 0.4 : 1));
        var title = segment.Subtask is { } id ? $"{id} {segment.Title}" : segment.Title;
        var words = Parts.Text(title, Face.Fine, waits && !asks ? Theme.Dim : Theme.Ink);
        words.Margin = new(8, 0, 4, 1);
        // Where not even a letter fits they would reach out of it.
        var room = new Grid { Children = { words } };
        room.SizeChanged += (_, e) => words.Visibility = e.NewSize.Width < 32 ? Visibility.Collapsed : Visibility.Visible;
        var edge = Ground(asks ? Theme.You : hue.Brush());
        (edge.Width, edge.HorizontalAlignment) = (2, HorizontalAlignment.Left);
        var inside = new Grid { Background = Theme.Pane, Children = { ground, room, edge } };
        if (cut)
        {
            var end = Ground(Theme.You);
            (end.Width, end.HorizontalAlignment) = (3, HorizontalAlignment.Right);
            inside.Children.Add(end);
        }
        if (picked) inside.Children.Add(new Border { BorderBrush = hue.Brush(), BorderThickness = new(1.5), CornerRadius = Radius.Chip, IsHitTestVisible = false });
        var button = Parts.Bare(inside, title, () => { if (segment.Subtask is { } of) panel.Show(new PanelTab.Subtask(of)); else OwnWork(segment.From); });
        (button.VerticalContentAlignment, button.BorderThickness, button.CornerRadius) = (VerticalAlignment.Stretch, new(0), Radius.Chip);
        AutomationProperties.SetItemStatus(button, segment.Pill.Text);
        return Said(button, $"{title} · {segment.Pill.Text}");
    }

    /// <summary>From the lead's row down to the one who got it, ending in a dot.</summary>
    private static Grid HandedOut(Hue hue)
    {
        var line = Ground(hue.Brush());
        (line.Width, line.HorizontalAlignment, line.Margin) = (1, HorizontalAlignment.Center, new(0, 0, 0, 5));
        var dot = new Ellipse { Width = 5, Height = 5, Fill = hue.Brush(), VerticalAlignment = VerticalAlignment.Bottom };
        var drawn = new Grid { Opacity = 0.65, IsHitTestVisible = false, Children = { line, dot } };
        AutomationProperties.SetAccessibilityView(drawn, AccessibilityView.Raw);
        return drawn;
    }
}
