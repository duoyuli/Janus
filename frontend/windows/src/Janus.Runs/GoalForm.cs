using Janus.Base;
using Janus.Design;
using Janus.State;
using Janus.Wire;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;

namespace Janus.Runs;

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

    public GoalForm(GoalSheet sheet) : this(sheet.Run, sheet.Run.View.Team, sheet.Run.Lead.Session.Mode, new(sheet.Run.View.Team.Goal)) { }

    private GoalForm(RecordModel run, TeamView team, Mode mode, Draft draft)
        : base(run.Root, L.Text("目标"), mode.Enabled ? L.Text("告诉负责人") : L.Text("关闭"), () => Tell(run, mode, draft), mode.Enabled ? L.Text("改完告诉负责人：它把这当作新的目标；正在忙的话，先打断这一轮再交给它。") : mode.Placeholder, width: 620)
    {
        (now, this.draft) = (team.Goal, draft);
        // As it was written, like the message it was given in.
        static TextBlock Whole(string goal)
        {
            var words = Parts.Text(goal, wrap: true);
            (words.IsTextSelectionEnabled, words.LineHeight) = (true, Reading.LineHeight);
            return words;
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
