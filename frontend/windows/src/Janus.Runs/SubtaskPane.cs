using Janus.Base;
using Janus.Design;
using Janus.Review;
using Janus.Session;
using Janus.State;
using Janus.Wire;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;

namespace Janus.Runs;

/// <summary>One subtask in the panel: whose it is and how it stands, then its session, to follow and to step into, what was asked for, and what came of it.</summary>
public sealed partial class SubtaskPane : View
{
    private enum Part { Session, Brief, Result, Course }

    private readonly RecordModel run;
    private readonly SidePanel panel;
    private readonly AppServices services;
    private readonly SideWindows windows;
    private readonly string id;
    private readonly Conversation talk;
    private readonly Beside beside;
    private readonly KeyedPanel head = new() { Spacing = 10, Padding = new(16, 14, 16, 10) }, words = new() { Spacing = 10 };
    private readonly Border shows = new();
    private readonly ScrollViewer read;
    private ConversationView? session;
    /// <summary>Null until the person picks one: its session once there is one, before that what it is for.</summary>
    private Part? picked;
    private bool traced;
    /// <summary>How many of the newest steps of its trace show.</summary>
    private int shown = TraceList.Batch;

    public SubtaskPane(RecordModel run, SidePanel panel, AppServices services, SideWindows windows, string id)
    {
        (this.run, this.panel, this.services, this.windows, this.id) = (run, panel, services, windows, id);
        talk = run.Talk(new(SessionTarget.Kind.Subtask, id));
        read = PanelTabs.Scroll(words);
        beside = new Documents(run.Root, windows).Links(run, this);
        var page = new Grid { RowDefinitions = { new() { Height = GridLength.Auto }, new() }, Children = { head, shows } };
        Grid.SetRow(shows, 1);
        Content = page;
        Watch(run, Draw, nameof(RecordModel.View));
        Watch(talk, Draw, nameof(Conversation.Rows), nameof(Conversation.Waiting));
        SizeChanged += (_, e) =>
        {
            if (Low(e.NewSize.Height) != Low(e.PreviousSize.Height)) Draw();
        };
    }

    /// <summary>Too low for whose it is, what is asked there and where to write, all at once.</summary>
    private static bool Low(double height) => height < 480;

    private void Draw()
    {
        var team = TeamView.Of(run.View);
        if (team.Subtask(id) is not { } task)
        {
            head.Show([]);
            words.Show([new("gone", run.Replay is null, () => Bits.Quiet(run.Replay is null ? L.Text($"这个任务里没有 {id}。") : L.Text("在当前回放位置，这个子任务还不存在。")))]);
            Parts.Put(shows, read);
            return;
        }
        var part = picked ?? (talk.Rows.Count > 0 ? Part.Session : Part.Brief);
        var line = team.Line(task.Member);
        // What waits on the person goes before whose it is, which the tab says too.
        var gives = part == Part.Session && run.Live && talk.Waiting.Count > 0 && Low(ActualHeight);
        head.Show([
            .. gives ? Array.Empty<Keyed>() : [new("who", (run.Who(task.Member), line?.Setup, line?.Version, task.Standing, task.Pill.Tone), () => Bits.Who(run, task.Member, line, Bits.Standing(task.Standing, task.Pill.Tone))),
            new("title", task.Title, () => Bits.Read(task.Title, Face.Strong, Theme.Ink))],
            // It follows by itself only until the person picks one.
            new("part", picked is null ? part : null, () => new Segmented<Part>(L.Text("看这个子任务的什么"), [(Part.Session, L.Text("会话")), (Part.Brief, L.Text("要求")), (Part.Result, L.Text("结果")), (Part.Course, L.Text("经过"))], part, p =>
            {
                picked = p;
                Draw();
            })),
        ]);
        if (part == Part.Session)
        {
            Parts.Put(shows, session ??= new(run, talk, services, windows));
            return;
        }
        words.Show(part switch { Part.Brief => Brief(team, task), Part.Result => Result(team, task), _ => Course(team) });
        Parts.Put(shows, read);
    }

    private Keyed Markdown(string key, string text) => new(key, text, () =>
    {
        var drawn = new MarkdownView(services.Effects, beside: beside);
        drawn.Show(text);
        return drawn;
    });

    private static Keyed Words(string key, string text) => new(key, text, () => Bits.Read(text));

    /// <summary>What the lead asked for: its words, what the work is checked against, what it waits for and what waits for it, and where it runs.</summary>
    private IEnumerable<Keyed> Brief(TeamView team, Subtask task)
    {
        var page = team.Page(id);
        var lead = run.Who(SessionTarget.Lead.Id).Name;
        yield return new("from", lead, () => Bits.Quiet(L.Text($"{lead} 派的活。做完把结果交回给 {lead}。")));
        if (task.Description.Length > 0) yield return Markdown("description", task.Description);
        if (page.Structure.Length > 0) yield return Words("structure", page.Structure);
        if (talk.Session.Git is { Length: > 0 } git) yield return Words("git", git);
        if (task.Accept.Count > 0)
        {
            yield return new("accept title", null, () => Bits.Title(L.Text("验收标准")));
            yield return new("accept", task.Accept, () => Bits.Criteria(task.Accept));
        }
        foreach (var row in Others("before", L.Text("等它们做完才开始"), task.Deps).Concat(Others("after", L.Text("等它做完才开始"), page.Downstream))) yield return row;
        if (page.Setting.Count > 0)
            yield return new("setting", page.Setting, () => Parts.Fold(() => Parts.Text(L.Text("运行环境"), Face.Note, Theme.Dim), L.Text("运行环境"), false, _ => { },
                () => Parts.Column(6, [.. page.Setting.Select(s => Parts.Column(0, Parts.Text(s.Label, Face.Fine, Theme.Faint), Bits.Read(s.Value)))])));

        IEnumerable<Keyed> Others(string key, string title, Many<string> ids) => ids.Count == 0 ? [] :
            [new($"{key} title", null, () => Bits.Title(title)), .. ids.Select(other => new Keyed($"{key} {other}", SubtaskLine.Drawn(run, other), () => SubtaskLine.Of(run, other)))];
    }

    /// <summary>What happened to it: what was said about it, then its trace, which is long, folded until asked for.</summary>
    private IEnumerable<Keyed> Course(TeamView team)
    {
        var (posts, trace) = (team.Course(id), talk.Trace);
        if (posts.Count == 0 && trace.Count == 0) yield return new("none", null, () => Bits.Quiet(L.Text("还没有发生什么。")));
        foreach (var post in posts) yield return new($"post {post.Seq}", (post, PostView.Drawn(run, post)), () => PostView.Of(run, post, services.Effects, beside, within: true));
        if (trace.Count > 0)
            yield return new("trace", (trace.Count, traced, shown), () => Parts.Fold(() => Parts.Text(L.Text($"执行轨迹 {trace.Count} 条"), Face.Note, Theme.Dim), L.Text($"执行轨迹 {trace.Count} 条"), traced, open => traced = open,
                () => TraceList.Of(trace, services.Effects, shown, more =>
                {
                    shown = more;
                    Draw();
                }, seq => run.ShowAudit(seq))));
        if (trace.Count > 0) yield return new("audit", null, () => Parts.Link(L.Text("在审计日志中查看"), () => run.ShowAudit(subtask: id)));
    }

    /// <summary>What came of it: each try and why it ended, the result in the words of who did it, and what was found wrong with it.</summary>
    private IEnumerable<Keyed> Result(TeamView team, Subtask task)
    {
        var issues = team.Page(id).Issues;
        if (task.Tries.Count < 2 && task.Tries.All(t => t.Problem is null) && task.Summary.Length == 0 && issues.Count == 0 && task.Outputs.Count == 0) yield return new("none", null, () => Bits.Quiet(L.Text("还没有结果。")));
        // Told once tried more than once, or when a try failed.
        if (task.Tries.Count > 1 || task.Tries.Any(t => t.Problem is not null))
            foreach (var t in task.Tries)
                yield return new($"try {t.N}", t, () => Parts.Column(6,
                    Parts.Row(8, 1, Parts.Text(L.Text($"第 {t.N} 次"), Face.Note), Bits.Standing(t.Pill.Text, t.Pill.Tone), Parts.Text(Format.When(t.Start, Format.NowMs()), Face.Fine, Theme.Faint)),
                    t.Problem is { } problem ? ProblemView.Note(problem, run.Root) : null));
        if (task.Summary.Length > 0) yield return Markdown("summary", task.Summary);
        if (issues.Count > 0) yield return new("issues title", null, () => Bits.Title(L.Text("问题")));
        foreach (var issue in issues)
            yield return new($"issue {issue.Id}", issue, () =>
            {
                var number = Bits.Id(issue.Id);
                number.VerticalAlignment = VerticalAlignment.Top;
                return Parts.Row(8, 1, number, Parts.Column(2, Bits.Read(issue.Text, Face.Text, Theme.Ink), issue.Detail.Length == 0 ? null : Bits.Read(issue.Detail)), Bits.Standing(issue.Pill.Text, issue.Pill.Tone));
            });
        if (task.Outputs.Count > 0)
        {
            yield return new("made title", null, () => Bits.Title(L.Text("产出")));
            foreach (var output in task.Outputs) yield return new($"made {output.Seq} {output.Path}", output, () => OutputLine.Of(run, windows, output));
        }
    }
}
