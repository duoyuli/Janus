using Janus.Base;
using Janus.Design;
using Janus.People;
using Janus.Session;
using Janus.State;
using Janus.Wire;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;

namespace Janus.Runs;

/// <summary>Bringing others into a task or taking them out, once it is under way.</summary>
public sealed partial class CrewForm : SheetFrame
{
    private readonly CrewSheet sheet;

    public CrewForm(CrewSheet sheet) : base(sheet.Run.Root, L.Text("加人或换人"), L.Text("就这样改"), () => Change(sheet), L.Text("前面的内容都保留。负责人会知道谁来了、谁走了；走的人做完的事都在。"))
    {
        this.sheet = sheet;
        var add = AddPeople.Button(sheet.Run.Root, L.Text("加人"), sheet.Draft);
        add.HorizontalAlignment = HorizontalAlignment.Left;
        Form = Parts.Column(12, new CrewRows(sheet.Run.Root, sheet.Draft), add);
        Watch(sheet.Draft, Check);
    }

    private void Check()
    {
        var crew = sheet.Draft.Crew;
        Dirty = !crew.Same(sheet.Now);
        Blocked = crew.Lead is null || crew.Sessions < 2 ? L.Text("队伍里要有负责人和至少一位协作者。") : Dirty ? null : L.Text("还没有改动。");
    }

    private static async Task Change(CrewSheet sheet)
    {
        if (await sheet.Run.Change(sheet.Draft.Crew)) sheet.Run.Root.CloseSheet();
    }
}

/// <summary>A task's goal whole. A new one goes to the lead as its own goal command; the title stays. Only to read while the lead cannot be written to.</summary>
public sealed partial class GoalForm : SheetFrame
{
    /// <summary>What is written; the main action, which the frame is made with, sends it.</summary>
    private sealed class Draft(string text)
    {
        public string Text { get; set; } = text;
    }

    private readonly string now;
    private readonly Draft draft;

    public GoalForm(GoalSheet sheet, AppServices services) : this(sheet.Run, services, sheet.Run.View.Team, sheet.Run.Lead.Session.Mode, new(sheet.Run.View.Team.Goal)) { }

    private GoalForm(RecordModel run, AppServices services, TeamView team, Mode mode, Draft draft)
        : base(run.Root, L.Text("目标"), mode.Enabled ? L.Text("告诉负责人") : L.Text("关闭"), () => Tell(run, mode, draft), mode.Enabled ? L.Text("改完告诉负责人：它把这当作新的目标；正在忙的话，先打断这一轮再交给它。") : mode.Placeholder, width: 620)
    {
        (now, this.draft) = (team.Goal, draft);
        MarkdownView Whole(string goal)
        {
            var view = new MarkdownView(services.Effects);
            view.Show(goal);
            return view;
        }
        FrameworkElement goal = mode.Enabled ? new TextField(L.Text("目标"), now, Wrote, lines: 220) : Whole(now);
        Form = Parts.Column(14, goal, team.FirstGoal is { } first ? Parts.Fold(() => Parts.Text(L.Text("最初的目标"), Face.Note, Theme.Dim), L.Text("最初的目标"), false, _ => { }, () => Whole(first)) : null);
        if (mode.Enabled) Wrote(now);
        else OnlyReads();
    }

    private static async Task Tell(RecordModel run, Mode mode, Draft draft)
    {
        if (!mode.Enabled || await run.Act(Json.Of(("type", "goal"), ("text", draft.Text.Trim())))) run.Root.CloseSheet();
    }

    private void Wrote(string text)
    {
        draft.Text = text;
        Dirty = text.Trim() != now.Trim();
        Blocked = text.Trim().Length == 0 ? L.Text("目标不能空着。") : Dirty ? null : L.Text("还没有改动。");
    }
}
