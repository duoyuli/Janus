using Janus.Base;
using Janus.Design;
using Janus.State;
using Janus.Wire;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;

namespace Janus.Steward;

/// <summary>The panel beside the conversation: 记录, everything the steward did, by day, the newest first, each to undo where that can be.</summary>
internal sealed partial class StewardPanel : View
{
    private readonly StewardStore store;
    private readonly KeyedPanel head = new() { Padding = new(16, 8, 8, 8), BorderBrush = Theme.Line, BorderThickness = new(0, 0, 0, 1) }, days = new();

    public StewardPanel(StewardStore store)
    {
        this.store = store;
        var column = Parts.Column(0, Parts.Intro(L.Text("管家做的每件事都记在这里，能撤销的在这里撤销。")), days);
        (column.MaxWidth, column.Padding) = (PanelRoom.Text + 32, new(16, 11, 16, 24));
        var scroll = new ScrollViewer { Content = column, HorizontalScrollBarVisibility = ScrollBarVisibility.Disabled };
        Grid.SetRow(scroll, 1);
        Content = new Grid { RowDefinitions = { new() { Height = GridLength.Auto }, new() }, Children = { head, scroll } };
        Watch(store, DrawHead, nameof(StewardStore.Full));
        Watch(store, Draw, nameof(StewardStore.Read));
    }

    private void DrawHead() => head.Show([new("head", store.Full, () => Parts.Row(4, 0, Parts.Heading(Parts.Text(L.Text("记录"), Face.Strong)),
        PanelBeside.FullButton(store.Full, full => store.Full = full), Parts.Symbol(Icon.Close, L.Text("关上右边一栏"), () => store.Tab = null)))]);

    private void Draw()
    {
        if (store.View is not { } view) return;
        days.Show(view.Activity.Count == 0 ? [new("none", null, () => Parts.Empty(L.Text("还没有。")))] : view.Activity.Select(d => new Keyed(d.Day, d, () => Day(d))));
    }

    private StackPanel Day(StewardDay day)
    {
        var column = Parts.Column(0, [Lines.Title(day.Day), .. day.Rows.Select(Row)]);
        column.Margin = new(0, 8, 0, 14);
        return column;
    }

    private FrameworkElement Row(StewardAct act)
    {
        var line = StewardParts.Readable(act.Line);
        UIElement? end = null;
        if (act.Undone)
        {
            StewardParts.Struck(line);
            end = Parts.Text(act.Undo.Done, Face.Note, Theme.Faint);
        }
        else if (act.Undoes is { } id) end = StewardParts.Link(act.Undo.Do, L.Text($"{act.Undo.Do}：{act.Line}"), () => store.Undo(id));
        var at = Parts.Text(act.At, Face.MonoText, Theme.Faint);
        at.VerticalAlignment = VerticalAlignment.Top;
        var row = Lines.Line(at, Parts.Column(1, line, Parts.Text(act.Kind, Face.Note, Theme.Faint)), end);
        if (act.Detail.Length > 0) ToolTipService.SetToolTip(row, act.Detail);
        return row;
    }
}
