using Janus.Base;
using Janus.Design;
using Janus.State;
using Janus.Wire;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Automation.Peers;
using Microsoft.UI.Xaml.Controls;
using Windows.System;

namespace Janus.Steward;

/// <summary>A follow-up while some are picked: the whole row picks it. Nothing else in it can be pressed.</summary>
internal static class FollowUpPick
{
    public static string Key(FollowUp f) => "pick " + f.Id;

    /// <summary>The box of a row made by <see cref="Row"/>.</summary>
    public static CheckBox? Box(UIElement? row) => ((row as Border)?.Child as Panel)?.Children.OfType<CheckBox>().FirstOrDefault();

    public static Keyed Row(StewardStore store, FollowUp f, bool on) => new(Key(f), (f, on), () =>
    {
        var quiet = on ? Theme.Dim : Theme.Faint;
        var words = Parts.Text(f.Text, color: f.State == FollowUpState.Open ? null : quiet, wrap: true);
        if (f.State == FollowUpState.Done) StewardParts.Struck(words).Foreground = quiet;
        // One already picked stays so with Shift held, and its box goes back.
        var box = StewardParts.Box(f.Text, on, to => Task.FromResult(store.Turn(f, TextField.Held(VirtualKey.Shift)) == to));
        // The row takes the pointer, wherever on it; the box the keyboard and the screen reader.
        box.IsHitTestVisible = false;
        var line = (Border)Lines.Line(box, Parts.Column(2, words, StewardFollowUps.About(null, f, quiet)));
        var row = (Grid)line.Child;
        (row.Background, row.CornerRadius) = (on ? Theme.Chosen : Theme.Clear, Radius.Control);
        row.Tapped += (_, _) => box.IsChecked = box.IsChecked is not true;
        return line;
    });
}

/// <summary>The foot of the panel while follow-ups are picked: how many, what can be done with them, a way out.</summary>
internal sealed partial class PickBar : View
{
    private readonly StewardStore store;
    private readonly KeyedPanel parts = new();
    private bool busy;

    public PickBar(StewardStore store)
    {
        this.store = store;
        Content = parts;
        Watch(store, Draw, nameof(StewardStore.Picking), nameof(StewardStore.Read));
    }

    private void Draw()
    {
        if (store.Picking is null)
        {
            parts.Show([]);
            return;
        }
        var picked = store.Picked;
        var (n, open) = (picked.Count, picked.Count(f => f.State == FollowUpState.Open));
        parts.Show([new("bar", (n, open, busy), () => Bar(n, open))]);
    }

    private Border Bar(int n, int open)
    {
        var said = Parts.Text(n == 0 ? L.Text("点一下选中，按住 Shift 选一段") : L.Text($"已选 {n} 条"), color: n == 0 ? Theme.Dim : null, wrap: true);
        said.VerticalAlignment = VerticalAlignment.Center;
        AutomationProperties.SetLiveSetting(said, AutomationLiveSetting.Polite);
        var ignore = Act(open == 0 ? L.Text("忽略") : L.Text($"忽略 {open} 条"), SettleAs.Dismissed, open > 0,
            open > 0 ? L.Text("以后不再记一样的，30 天内能重新打开") : n == 0 ? L.Text("先选几条") : L.Text("选中的都处理过了，不用忽略"));
        var delete = Act(n == 0 ? L.Text("删除") : L.Text($"删除 {n} 条"), SettleAs.Deleted, n > 0, n > 0 ? L.Text("从列表里去掉，以后不再记一样的") : L.Text("先选几条"));
        var leave = Parts.Link(L.Text("取消"), store.StopPicking);
        leave.VerticalAlignment = VerticalAlignment.Center;
        ToolTipService.SetToolTip(leave, L.Text("退出选择（esc）"));
        return new()
        {
            Child = Parts.Row(8, 0, said, ignore, delete, leave), Background = Theme.Up, BorderBrush = Theme.Line2, BorderThickness = new(1), CornerRadius = Radius.Pane, Padding = new(14, 8, 8, 8),
        };
    }

    private UIElement Act(string label, SettleAs how, bool on, string help)
    {
        var button = KeyedPanel.Renamed(Parts.Plain(label, async () =>
        {
            if (busy) return;
            busy = true;
            Draw();
            try { await store.SettlePicked(how); }
            finally
            {
                busy = false;
                Draw();
            }
        }), how.ToString());
        button.IsEnabled = on && !busy;
        return Parts.Helped(button, help);
    }
}
