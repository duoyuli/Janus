using Janus.Base;
using Janus.Design;
using Janus.People;
using Janus.State;
using Janus.Wire;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;

namespace Janus.Runs;

/// <summary>What can be done to the whole of a task, as the server allows it, and who is on it, at the end of its title.</summary>
public sealed partial class TeamTools : View
{
    private readonly RecordModel run;
    private readonly AppServices services;
    private readonly KeyedPanel tools = new() { Orientation = Orientation.Horizontal, Spacing = 6 };

    public TeamTools(RecordModel run, AppServices services)
    {
        (this.run, this.services) = (run, services);
        Content = tools;
        Watch(run, Draw, nameof(RecordModel.View));
    }

    /// <summary>Stop the task, once the person said so.</summary>
    public static async Task Stop(RecordModel run, AppServices services)
    {
        if (await services.Effects.Ask(new(L.Text("停止这个任务？"), L.Text("所有会话都会结束，已有改动保留。停了就不能再继续。"), L.Text("停止")))) await run.Act(Json.Of(("type", "cancel")));
    }

    private void Draw()
    {
        var team = TeamView.Of(run.View);
        var change = team.Paused ? "resume" : "pause";
        var on = new Many<Person>([.. team.Members.Where(m => !m.Left).OrderByDescending(m => m.Lead).Select(m => run.Who(m.Id))]);
        var may = team.May("crew");
        tools.Show([
            new("goal", null, () => Small(L.Text("目标"), L.Text("看整段目标，或者改了告诉负责人"), () =>
            {
                run.Root.Show(new GoalSheet(run));
                return Task.CompletedTask;
            })),
            .. team is { AtWork: true, Start: > 0 } && run.Live && run.View.Label.Tone == Tone.Blue
                ? [new Keyed("clock", (team.Start, run.View.Label.Text), () => Bits.Tip(Parts.Ticking(() => Format.Dur(Format.NowMs() - team.Start), Face.MonoText, Theme.Dim), run.View.Label.Text))] : Array.Empty<Keyed>(),
            .. team.May(change) ? [new Keyed("pause", team.Paused, () => Small(team.Paused ? L.Text("继续") : L.Text("暂停"), team.Paused ? L.Text("接着派活") : L.Text("不再派新活，已开工的照常做完"),
                () => run.Act(Json.Of(("type", change)))))] : Array.Empty<Keyed>(),
            .. team.May("cancel") ? [new Keyed("stop", null, () => Small(L.Text("停止"), L.Text("结束这个任务的所有会话"), () => Stop(run, services)))] : Array.Empty<Keyed>(),
            new("people", (on, may, team.WhyNot("crew")), () => People(on, may, team.WhyNot("crew"))),
        ]);
    }

    /// <summary>Who is on it, and the way to bring in more.</summary>
    private FrameworkElement People(Many<Person> on, bool may, string whyNot)
    {
        var faces = new Avatars(run.Root, on, 18, 4) { Margin = new(6, 0, 6, 0) };
        if (!may) return Bits.Tip(faces, string.Join('\n', new[] { string.Join(L.Text("、"), on.Select(p => p.Name)), whyNot }.Where(s => s.Length > 0)));
        var button = Parts.Bare(Parts.Line(0, faces, Parts.Symbol(Icon.Plus, 11)), L.Text("加人或换人"), () => run.Root.Show(new CrewSheet(run)));
        button.Padding = new(0, 4, 8, 4);
        return Bits.Tip(button, L.Text("加人或换人"));
    }

    private static Button Small(string label, string help, Func<Task> act)
    {
        var button = Parts.Plain(label, () => _ = act());
        (button.Padding, button.FontSize) = (new(10, 3, 10, 4), Face.Note.Size);
        return Bits.Tip(button, help);
    }
}
