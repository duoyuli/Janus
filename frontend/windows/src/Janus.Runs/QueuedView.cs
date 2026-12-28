using Janus.Base;
using Janus.Design;
using Janus.State;
using Janus.Wire;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Controls;

namespace Janus.Runs;

/// <summary>A task that waits for its turn: what it will do, why it waits, and starting it now or cancelling it. One stopped while it waited has nothing more to show.</summary>
public sealed partial class QueuedView : View
{
    private readonly RecordModel run;
    private readonly AppServices services;
    private readonly KeyedPanel rows = new() { Spacing = 20, MaxWidth = 720, Padding = new(24) };

    public QueuedView(RecordModel run, AppServices services)
    {
        (this.run, this.services) = (run, services);
        Content = new ScrollViewer { Content = rows, HorizontalScrollMode = ScrollMode.Disabled, HorizontalScrollBarVisibility = ScrollBarVisibility.Disabled };
        Watch(run, Draw, nameof(RecordModel.View));
    }

    private void Draw()
    {
        var team = TeamView.Of(run.View);
        var (waits, may) = (team.Status == "queued", team.May("start"));
        rows.Show([
            new("title", run.View.Title, () => Parts.Heading(Parts.Text(run.View.Title, Face.Heading, wrap: true))),
            new("goal", run.View.Goal, () => new Border
            {
                Child = Bits.Read(run.View.Goal, Face.Text, Theme.Ink), Background = Theme.Said, CornerRadius = Radius.Box, Padding = new(14, 10, 14, 11), HorizontalAlignment = HorizontalAlignment.Right,
            }),
            new("standing", (run.View.Label, waits, may, team.WhyNot("start")), () => new Border
            {
                Child = Parts.Column(10, Parts.Text(run.View.Label.Text, Face.Strong),
                    Parts.Text(waits ? L.Text("同时做的任务已经到上限，前面的做完或暂停后，这个会自动开始。") : L.Text("排队时就停下了，没有人开始做。"), color: Theme.Dim, wrap: true),
                    waits ? Parts.Line(8, Start(team, may), Parts.Plain(L.Text("取消任务"), () => _ = TeamTools.Stop(run, services))) : null),
                Background = Theme.Up, CornerRadius = Radius.Pane, Padding = new(16, 14, 16, 14),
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
