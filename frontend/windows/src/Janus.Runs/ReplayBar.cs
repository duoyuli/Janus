using Janus.Base;
using Janus.Design;
using Janus.State;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Input;
using Windows.System;

namespace Janus.Runs;

/// <summary>Over the page while it shows an earlier moment: where that is among the events, the way through them, and back to now.</summary>
public sealed partial class ReplayBar : View
{
    private readonly RecordModel run;
    private readonly Slider place = new() { Minimum = 1, StepFrequency = 1, SmallChange = 1, LargeChange = 10, IsThumbToolTipEnabled = false, VerticalAlignment = VerticalAlignment.Center };
    private readonly TextBlock count = Parts.Text("", Face.MonoText, Theme.Dim), what = Parts.Text("", Face.Note, Theme.Dim);
    private readonly Button back, on;
    private readonly Border bar, shows = new();
    /// <summary>The slider is put where the page is: it was not moved by the person.</summary>
    private bool placing;

    public ReplayBar(RecordModel run)
    {
        this.run = run;
        back = Step(Icon.ChevronLeft, L.Text("上一条事件"), L.Text("上一条事件（←）"), VirtualKey.Left, -1);
        on = Step(Icon.ChevronRight, L.Text("下一条事件"), L.Text("下一条事件（→）"), VirtualKey.Right, 1);
        Parts.Named(place, L.Text("回放位置"));
        place.ValueChanged += (_, e) => { if (!placing) run.GoTo((int)Math.Round(e.NewValue)); };
        var title = Bits.Tip(Parts.Text(L.Text("回放"), Face.Strong), L.Text("只读，当时的状态"));
        var now = Bits.Tip(Parts.Primary(L.Text("回到实时"), () => run.GoTo(null)), L.Text("退出回放（Esc）"));
        var row = Parts.Row(10, 5, title, back, place, on, count, what, now);
        // In a narrow window it is shorter, and the words after it go first: the way back is always there.
        (row.ColumnDefinitions[2].Width, row.ColumnDefinitions[2].MinWidth, row.ColumnDefinitions[2].MaxWidth) = (new(1000, GridUnitType.Star), 60, 200);
        bar = new() { Child = row, Padding = new(24, 6, 14, 6), Background = Theme.Up2, BorderBrush = Theme.Line, BorderThickness = new(0, 0, 0, 1) };
        Content = shows;
        Watch(run, Draw, nameof(RecordModel.Replay));
        Watch(run.Audit, Draw, nameof(AuditLog.Events));
    }

    private void Draw()
    {
        // Its keys are only there while it is.
        Parts.Put(shows, run.Replay is null ? null : bar);
        if (run.Replay is not { } at) return;
        var (log, last) = (run.Audit, run.Last);
        if (!log.Loaded) _ = log.Load();
        placing = true;
        (place.Maximum, place.Value) = (Math.Max(2, last), at);
        placing = false;
        AutomationProperties.SetItemStatus(place, L.Text($"第 {at} 条，共 {last} 条"));
        count.Text = $"{at} / {last}";
        what.Text = at <= log.Events.Count && log.Events[at - 1] is var e ? $"{Format.Clock(e.At)} · {L.Text($"{run.Who(e.Actor).Name}：{e.Line}")}" : "";
        (back.IsEnabled, on.IsEnabled) = (at > 1, at < last);
    }

    private Button Step(Icon icon, string label, string help, VirtualKey key, int by)
    {
        var button = Bits.Tip(Parts.Symbol(icon, label, () => run.GoTo(run.Replay + by), size: 12), help);
        var press = new KeyboardAccelerator { Key = key };
        press.Invoked += (_, e) =>
        {
            // In a field the arrows are the caret's.
            if (FocusManager.GetFocusedElement(XamlRoot) is TextBox) return;
            run.GoTo(run.Replay + by);
            e.Handled = true;
        };
        button.KeyboardAccelerators.Add(press);
        button.KeyboardAcceleratorPlacementMode = KeyboardAcceleratorPlacementMode.Hidden;
        return button;
    }
}
