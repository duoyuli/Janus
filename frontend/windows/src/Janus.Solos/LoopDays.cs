using Janus.Base;
using Janus.Design;
using Janus.People;
using Janus.State;
using Janus.Wire;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Automation.Peers;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Shapes;

namespace Janus.Solos;

/// <summary>The day of a project's Loops, one above another: twelve hours back and twelve ahead, the present a line down the middle. A wake that found nothing is a hollow
/// square, one that handed something out a solid one in the watcher's color, one to come a ring. Picking a row shows that Loop under it.</summary>
public sealed partial class LoopDays : UserControl
{
    private const double Names = 144, Row = 34;

    private readonly Many<Loop> loops;
    private readonly List<(Canvas On, Loop Loop)> lanes = [];
    private readonly Canvas ruler = new() { Height = 20, Margin = new(Names, 0, 0, 0) };

    public LoopDays(AppStore store, Many<Loop> loops, string picked, Action<Loop> pick)
    {
        this.loops = loops;
        IsTabStop = false;
        var rows = Parts.Column(0);
        foreach (var loop in loops) rows.Children.Add(Line(store, loop, loop.Id == picked, pick));
        // The present, over every lane.
        var present = new Grid { IsHitTestVisible = false, Margin = new(Names, 0, 0, 0), Children = { new Rectangle { Width = 1, Fill = Theme.Accent, HorizontalAlignment = HorizontalAlignment.Center } } };
        AutomationProperties.SetAccessibilityView(ruler, AccessibilityView.Raw);
        Content = Parts.Named(Parts.Column(0, new Grid { Children = { rows, present } }, ruler), L.Text("值班的一天"));
        ruler.SizeChanged += (_, _) => Mark();
        var clock = DispatcherQueue.CreateTimer();
        clock.Interval = TimeSpan.FromMinutes(1);
        clock.Tick += (_, _) => Mark();
        Loaded += (_, _) => clock.Start();
        Unloaded += (_, _) => { if (!IsLoaded) clock.Stop(); };
    }

    private Button Line(AppStore store, Loop loop, bool on, Action<Loop> pick)
    {
        var name = Parts.Row(8, 1, new Avatar(store, loop.Person, 20), Parts.Text(loop.Title, Face.Note));
        (name.Width, name.Padding) = (Names, new(6, 0, 10, 0));
        var lane = new Canvas { Height = Row, Opacity = loop.Paused ? 0.35 : 1 };
        lanes.Add((lane, loop));
        var line = Parts.Row(0, 1, name, lane);
        (line.Height, line.CornerRadius) = (Row, Radius.Control);
        if (on) line.Background = Theme.Picked;
        var button = Parts.Bare(line, loop.Title, () => pick(loop));
        button.HorizontalAlignment = HorizontalAlignment.Stretch;
        AutomationProperties.SetHelpText(button, loop.When);
        if (on) AutomationProperties.SetItemStatus(button, L.Text("已选中"));
        ToolTipService.SetToolTip(button, L.Text($"{loop.Title}：{loop.When}"));
        return button;
    }

    /// <summary>Put every mark where it is now.</summary>
    private void Mark()
    {
        var (width, now) = (ruler.ActualWidth, Format.NowMs());
        if (width <= 0) return;
        foreach (var (lane, loop) in lanes) Mark(lane, loop, width, now);
        ruler.Children.Clear();
        foreach (var (at, text) in loops.Count == 0 ? [] : LoopLane.Hours(loops[0].Day, now))
        {
            var hour = Parts.Text(text, Face.Fine, Theme.Faint);
            (hour.Width, hour.TextAlignment) = (60, TextAlignment.Center);
            Canvas.SetLeft(hour, width * at - 30);
            ruler.Children.Add(hour);
        }
    }

    private static void Mark(Canvas lane, Loop loop, double width, double now)
    {
        lane.Children.Clear();
        void Put(Shape shape, double left, double top, double wide, double high)
        {
            (shape.Width, shape.Height) = (wide, high);
            Canvas.SetLeft(shape, left);
            Canvas.SetTop(shape, top);
            lane.Children.Add(shape);
        }
        Put(new Rectangle { Fill = Theme.Line }, 0, Row / 2 - 0.5, width, 1);
        Put(new Rectangle { Fill = Theme.Line }, 0, 0, 1, Row);
        var marks = LoopLane.Marks(loop.Day, now);
        // A Loop that looks every few minutes has its marks narrower, so they stay apart.
        var side = Math.Clamp(width / Math.Max(marks.Count, 1) * 0.75, 1.5, 9);
        foreach (var mark in marks)
        {
            var line = mark.State switch { WakeState.Failed => Theme.You, WakeState.Awake => loop.Person.Hue.Brush(), WakeState.Quiet => Theme.Faint, _ => Theme.Line2 };
            var round = mark.State is null ? side / 2 : Math.Min(2.5, side / 2);
            var shape = mark.State == WakeState.Dispatched ? new Rectangle { Fill = loop.Person.Hue.Brush() }
                : side > 3 ? new Rectangle { Fill = Theme.Pane, Stroke = line, StrokeThickness = 1.5 } : new Rectangle { Fill = line };
            (shape.RadiusX, shape.RadiusY) = (round, round);
            Put(shape, width * mark.At - side / 2, Row / 2 - 4.5, side, 9);
        }
    }
}
