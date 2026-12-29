using Janus.Base;
using Janus.Design;
using Janus.Session;
using Janus.State;
using Janus.Wire;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;

namespace Janus.Runs;

/// <summary>A task's page: the conversation with its lead under the team's timeline, and beside it what a member or a subtask did and the plan. While it waits for its turn,
/// what it will do and where it waits.</summary>
public sealed partial class RunPage : View
{
    private readonly RecordModel run;
    private readonly AppServices services;
    private readonly Func<UIElement> make;
    private readonly Border shows = new();
    private UIElement? team;
    private QueuedView? queued;

    /// <param name="work">What goes round work handed out from it.</param>
    public RunPage(RecordModel run, AppServices services, SideWindows windows, Func<RecordModel, Around> work) : this(run, services, () => new SessionPage(run, services, windows, Panes(run, services, windows) with
    {
        Above = Parts.Column(0, new ReplayBar(run), new TimelineView(run, run.Panel, run.RevealTurn)),
        Note = () => L.Text($"发给 {run.Who(SessionTarget.Lead.Id).Name}。要和别人说，点时间线上那个人的一段"),
        Tools = new TeamTools(run),
        Work = work,
    })) { }

    /// <param name="make">What shows once its turn has come.</param>
    private RunPage(RecordModel run, AppServices services, Func<UIElement> make)
    {
        (this.run, this.services, this.make) = (run, services, make);
        Content = shows;
        Watch(run, Draw, nameof(RecordModel.View), nameof(RecordModel.Replay));
    }

    private void Draw() => Parts.Put(shows, run.Loaded && run.Replay is null && TeamView.Of(run.View).Waits ? queued ??= new(run, services) : team ??= make());

    /// <summary>What the panel shows of a task besides what every record has, on its own page and in the panel of the chat that handed it out.</summary>
    public static Around Panes(RecordModel run, AppServices services, SideWindows windows) => new()
    {
        Tabs = [(new PanelTab.Plan(), L.Text("验收标准"), Icon.Plan)],
        Name = tab => tab switch
        {
            PanelTab.Subtask(var id) => $"{id} {run.Who(TeamView.Of(run.View).Subtask(id)?.Member ?? "").Name}",
            PanelTab.Member(var id) => run.Who(id).Name,
            PanelTab.Audit => L.Text("审计"),
            _ => "",
        },
        Pane = tab => tab switch
        {
            PanelTab.Subtask(var id) => new SubtaskPane(run, run.Panel, services, windows, id),
            PanelTab.Member(var id) => new MemberPane(run, run.Panel, services, windows, id),
            PanelTab.Plan => new PlanPane(run, run.Panel),
            PanelTab.Audit => new AuditPane(run, services.Effects),
            _ => throw new ArgumentOutOfRangeException(nameof(tab), tab, "no such tab in a task"),
        },
        Talk = talk => new RunPage(run, services, () => talk),
    };
}
