using Janus.Base;
using Janus.Design;
using Janus.Session;
using Janus.State;
using Janus.Wire;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Controls;

namespace Janus.Runs;

/// <summary>A task that waits for its turn, under the bar every record has: what it will do, why it waits, and starting it now or cancelling it. One stopped while it waited has nothing more to show.</summary>
public sealed partial class QueuedView : View
{
    private readonly RecordModel run;
    private readonly AppServices services;
    private readonly KeyedPanel rows = new() { Spacing = 20, Padding = new(24) };

    public QueuedView(RecordModel run, AppServices services)
    {
        (this.run, this.services) = (run, services);
        var below = new ScrollViewer { Content = Parts.Middle(rows, 720), HorizontalScrollMode = ScrollMode.Disabled, HorizontalScrollBarVisibility = ScrollBarVisibility.Disabled };
        Grid.SetRow(below, 1);
        Content = new Grid { RowDefinitions = { new() { Height = GridLength.Auto }, new() }, Children = { new SessionBar(run), below } };
        Watch(run, Draw, nameof(RecordModel.View));
    }

    private void Draw()
    {
        var team = TeamView.Of(run.View);
        var (waits, may) = (team.Status == "queued", team.May("start"));
        rows.Show([
            new("goal", (run.View.Goal, run.View.GoalImages, run.View.From?.By), () => SaidBubble.Of(run, new(run.View.Goal, run.View.GoalImages, "", run.View.From?.By))),
            new("standing", (run.View.Label, waits, may, team.WhyNot("start")), () => new Border
            {
                Child = Parts.Column(10, Parts.Text(run.View.Label.Text, Face.Strong),
                    Parts.Text(waits ? L.Text("同时做的任务已经到上限，前面的做完或暂停后，这个会自动开始。") : L.Text("排队时就停下了，没有人开始做。"), color: Theme.Dim, wrap: true),
                    waits ? Parts.Line(8, Start(team, may), Parts.Plain(L.Text("取消任务"), () => _ = run.Stop())) : null),
                Background = Theme.Up, BorderBrush = Theme.Edge, BorderThickness = new(1), CornerRadius = Radius.Pane, Padding = new(16, 14, 16, 14),
            }),
        ]);
    }

    private Button Start(TeamView team, bool may)
    {
        var start = Parts.Primary(L.Text("马上开工"), () => _ = run.Act(Json.Of(("type", "start"))));
        start.IsEnabled = may;
        AutomationProperties.SetHelpText(start, may ? L.Text("跳过排队，马上开工") : team.WhyNot("start"));
        return Bits.Tip(start, may ? L.Text("跳过排队，马上开工") : team.WhyNot("start"));
    }
}
