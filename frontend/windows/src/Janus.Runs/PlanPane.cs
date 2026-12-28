using Janus.Base;
using Janus.Design;
using Janus.People;
using Janus.Session;
using Janus.State;
using Janus.Wire;
using Microsoft.UI.Xaml;

namespace Janus.Runs;

/// <summary>A task's plan in the panel: the pieces, how they stand and what each is held to, who is on it, and what it used.</summary>
public sealed partial class PlanPane : View
{
    private readonly RecordModel run;
    private readonly SidePanel panel;
    private readonly KeyedPanel rows = new();

    public PlanPane(RecordModel run, SidePanel panel)
    {
        (this.run, this.panel) = (run, panel);
        Content = PanelTabs.Scroll(rows);
        Watch(run, Draw, nameof(RecordModel.View));
    }

    private void Draw()
    {
        var team = TeamView.Of(run.View);
        rows.Show([
            Title(L.Text("验收标准"), first: true),
            .. team.Subtasks.Count == 0 ? [new Keyed("none", null, () => Bits.Quiet(L.Text("负责人拆好子任务后，每一件的验收标准显示在这里。")))] : Array.Empty<Keyed>(),
            .. team.Subtasks.SelectMany(t => new[]
            {
                new Keyed(t.Id, SubtaskLine.Drawn(run, t.Id), () => SubtaskLine.Of(run, t.Id)),
                new Keyed($"{t.Id} accept", t.Accept, () => new Microsoft.UI.Xaml.Controls.Border { Child = Bits.Criteria(t.Accept), Padding = new(17, 0, 0, t.Accept.Count == 0 ? 0 : 9) }),
            }),
            Title(L.Text("成员"), first: false),
            .. team.Members.Select(m => new Keyed($"member {m.Id}", (m, run.Who(m.Id)), () => Member(m))),
            Title(L.Text("用量"), first: false),
            new("usage", null, () => new UsageView(run)),
        ]);
    }

    private static Keyed Title(string words, bool first) => new(words, null, () =>
    {
        var title = Parts.Heading(Parts.Text(words, Face.Section));
        title.Margin = new(0, first ? 0 : 26, 0, 8);
        return title;
    });

    private Microsoft.UI.Xaml.Controls.Button Member(MemberLine m)
    {
        var who = run.Who(m.Id);
        var name = Parts.Line(8, Parts.Text(who.Name), m.Lead ? Bits.Tag(L.Text("负责人")) : null, m.Left ? Bits.Tag(L.Text("已离开")) : null);
        var line = SubtaskLine.Across(Parts.Row(10, 1, new Avatar(run.Root, who, 22), Parts.Column(1, name, m.Doing.Length == 0 ? null : Bits.Tip(Parts.Text(m.Doing, Face.Note, Theme.Faint), m.Doing)), Bits.Standing(m.Pill.Text, m.Pill.Tone)),
            $"{who.Name} · {m.Pill.Text}", () => panel.Show(new PanelTab.Member(m.Id)));
        if (m.Left) line.Opacity = 0.6;
        return line;
    }
}
