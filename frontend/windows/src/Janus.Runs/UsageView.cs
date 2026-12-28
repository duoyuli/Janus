using Janus.Base;
using Janus.Design;
using Janus.People;
using Janus.Session;
using Janus.State;
using Janus.Wire;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Controls;

namespace Janus.Runs;

/// <summary>What a task used: the whole in a line, its time counted on while it works, the numbers under it, and what each subtask and member used of it.</summary>
public sealed partial class UsageView : View
{
    private readonly RecordModel run;
    private readonly KeyedPanel rows = new() { Spacing = 8 };
    private bool each;

    public UsageView(RecordModel run)
    {
        this.run = run;
        Content = rows;
        Parts.Named(this, L.Text("这次任务的用量明细"));
        Watch(run, Draw, nameof(RecordModel.Usage), nameof(RecordModel.View));
    }

    private void Draw()
    {
        if (run.Usage is not { } used)
        {
            rows.Show([new("reading", null, () => Bits.Quiet(L.Text("正在读取…")))]);
            return;
        }
        var (ticks, words) = (run.Ticks, run.Used(Format.NowMs()));
        rows.Show([
            new("total", ticks ? (used, run.View.Team.Progress) : words, () =>
            {
                // The first line stays as wide as the panel: it wraps, whatever the clock says.
                var line = ticks ? Parts.Ticking(() => run.Used(Format.NowMs()).Line, Face.Text, Theme.Dim) : Parts.Text(words.Line, color: Theme.Dim);
                (line.TextWrapping, line.TextTrimming) = (TextWrapping.Wrap, TextTrimming.None);
                AutomationProperties.SetName(line, words.Voice);
                return Bits.Tip(line, words.Voice);
            }),
            .. used.Reminders is { } told ? [new Keyed("reminders", told, () => Bits.Read(told, color: Theme.You))] : Array.Empty<Keyed>(),
            .. used.Rows.Select(r => new Keyed($"row {r.Label}", r, () => Bits.Tip(Row(r), r.Help))),
            new("sessions", used.Sessions, () => Bits.Quiet(used.Sessions)),
            new("each", (used.Subtasks, used.Members), () => Parts.Fold(() => Parts.Text(L.Text("每个子任务和成员用了多少"), Face.Note, Theme.Dim), L.Text("每个子任务和成员用了多少"), each, open => each = open, () => Each(used))),
        ]);
    }

    private static Grid Row(Usage.Row row)
    {
        var label = Parts.Text(row.Label, Face.Note, Theme.Faint);
        (label.Width, label.VerticalAlignment) = (96, VerticalAlignment.Top);
        return Parts.Row(8, 1, label, Bits.Read(row.Value));
    }

    private StackPanel Each(Usage used) => used.Subtasks.Count + used.Members.Count == 0 ? Parts.Column(0, Bits.Quiet(L.Text("还没有子任务和会话。"))) : Parts.Column(0, [
        .. used.Subtasks.Select(s => Share(s, Bits.Id(s.Id), run.View.Team.Subtask(s.Id)?.Title ?? s.Id, new PanelTab.Subtask(s.Id))),
        .. used.Members.Select(m => Share(m, new Avatar(run.Root, run.Who(m.Id), 16), run.Who(m.Id).Name, new PanelTab.Member(m.Id))),
    ]);

    private Button Share(Usage.Share share, FrameworkElement mark, string name, PanelTab to) =>
        Bits.Tip(SubtaskLine.Across(Parts.Row(8, 1, mark, Parts.Text(name, Face.Note), Parts.Text(share.Text, Face.Note, Theme.Faint)), $"{name} · {share.Text}", () => run.Panel.Show(to)), share.Help);
}
