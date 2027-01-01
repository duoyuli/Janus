using Janus.Base;
using Janus.Design;
using Janus.People;
using Janus.Platform;
using Janus.Review;
using Janus.State;
using Janus.Wire;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Media;

namespace Janus.Session;

/// <summary>How the rows of a conversation look (`Row`): who speaks, one line for what the turn did, its calls, its words, the files it changed. The server groups
/// and words them.</summary>
internal sealed class RowPainter(RecordModel run, Conversation talk, ISystemEffects effects, Beside beside)
{
    /// <summary>The newest calls of a group, drawn at first; one only a couple longer shows whole.</summary>
    private const int Calls = 6, Slack = 2;
    private const int Files = 4;
    /// <summary>Under a line that folds: where its words begin.</summary>
    private const double Inset = 15;

    /// <summary>What the person opened inside a row: a call, a thought, the rest of a list. A row drawn again keeps it.</summary>
    private readonly HashSet<string> opened = [];

    private readonly ShownViews shown = new(run, beside);

    private RecordView View => run.View;

    /// <summary>The space the server puts above a row, in pixels.</summary>
    public static double Space(Gap gap) => gap switch
    {
        Gap.Round => 20,
        Gap.Block => 10,
        Gap.Half => 5,
        Gap.Line => 4,
        Gap.Loose => 8,
        _ => 0,
    };

    /// <summary><paramref name="row"/> to draw under <paramref name="above"/>; null at the top of the conversation.</summary>
    public Keyed Of(Row row, Row? above)
    {
        var stand = row.Under(above);
        // What the row shows besides itself, so that it is drawn again when that changes.
        object? beside = row switch
        {
            Row.Head head => (Whose(head), head.Running ? talk.Session.Quiet : null, Called(head.Step), talk.Holds(head.Id)),
            Row.Activity activity => new Many<Json>([.. activity.Calls.Select(Called)]),
            Row.Post post => PostView.Drawn(run, post.News, talk),
            Row.Item { Piece.Line: Line.Dispatched given } => View.Dispatched.Item(given.Id),
            Row.Item { Piece.Line: Line.HandedBack back } => (View.Dispatched.Item(back.Id) is not null, back.Asks is { } asked ? AskedView.Drawn(run, talk, asked) : null),
            Row.Item { Piece.Line: Line.Asked(var asked) } => AskedView.Drawn(run, talk, asked),
            Row.Item { Piece.Line: Line.Proposal } => run.Root.StartsWork?.Recruits(run.Id),
            _ => null,
        };
        return new($"{row.Id}", (row, stand, beside), () =>
        {
            var drawn = Draw(row, stand.Named);
            if (stand.Again) drawn = Parts.Column(6, SpeakerLine.Of(run.Root, run.Speaker(SessionTarget.Lead.Id)), drawn);
            // What the view holds on to while rows above it change.
            drawn.CanBeScrollAnchor = true;
            drawn.Margin = new(0, Space(stand.Gap), 0, 0);
            return drawn;
        });
    }

    private FrameworkElement Draw(Row row, bool named) => row switch
    {
        Row.Section section => Parts.Column(6, [Piece(section.Opening), .. section.Injected.Select(Piece)]),
        Row.Item item => Piece(item.Piece),
        Row.Head head => Head(head),
        Row.Activity activity => Activity(activity),
        Row.Text { Spoken: { } said } text => ReplyFoot.Under(Words(text.Id, text.Words, Theme.Ink, text.Whole), said, run.Root.Copy),
        Row.Text text => Words(text.Id, text.Words, text.Reply ? Theme.Ink : Theme.Dim, text.Whole),
        Row.Edits edits => Edits(edits),
        Row.Older older => OlderLink(Math.Min(Conversation.Batch, older.Count), older.Count, () => run.Older(talk, older)),
        Row.Post post => PostView.Of(run, post.News, effects, beside, shown, talk, named: named, whole: post.Whole, turn: post.Whole is { } all ? () => run.Set(talk, post.Id, !all) : null),
        _ => new Border(),
    };

    /// <summary>What brings <paramref name="next"/> of the <paramref name="count"/> older rows that are not there.</summary>
    public static Button OlderLink(int next, int count, Action action) => Parts.Link(L.Text($"显示更早的 {next} 条（还有 {count} 条）"), action);

    // MARK: Who speaks, and what the turn did

    /// <summary>A turn that just began has nothing yet that says whose it is.</summary>
    private Speaker Whose(Row.Head head) => head.Member.Length > 0 ? run.Speaker(head.Member) : run.With(talk.Target);

    private StackPanel Head(Row.Head head)
    {
        FrameworkElement Line() => head.Running ? Going(head) : Parts.Text(head.Summary, Face.Note, Theme.Faint);
        return Parts.Column(6, SpeakerLine.Of(run.Root, Whose(head)),
            head.Open is { } open ? Parts.FoldLine(Line(), open ? L.Text("收起这一轮的工作过程") : L.Text("展开这一轮的工作过程"), open, () => run.Set(talk, head.Id, !open)) : head.Running || talk.Holds(head.Id) ? Line() : null);
    }

    /// <summary>What the turn is at, a light passing over it; after a while without a word from the agent, that too.</summary>
    private Grid Going(Row.Head head, bool counts = true)
    {
        var quiet = talk.Session.Quiet is { } q ? Parts.Ticking(() => q.At(Format.NowMs()) ?? "", Face.Note, Theme.Faint) : null;
        if (quiet is not null) ToolTipService.SetToolTip(quiet, talk.Session.Quiet!.Help);
        // Where there is no room for all of it, what it is at is cut short: whom it waits for is what the person looks for, and no light passes over that, as nothing moves until they
        // answer; how long nothing came is said nowhere else.
        var waits = (head.Step?.Line is Line.Subagent { State: Line.Subagent.States.Asking } one ? one.Badge?.Text : (head.Step?.Line as Line.Tool)?.Asks) is { Length: > 0 } asks ? Parts.Text($"· {asks}", Face.Note, Theme.Dim) : null;
        var line = Parts.Row(8, 0, Parts.Row(4, 0, Shimmer.Over(Parts.Ticking(() => Running(head, counts), Face.Note, Theme.Dim)), waits), quiet);
        line.HorizontalAlignment = HorizontalAlignment.Left;
        return line;
    }

    /// <summary>The same line without its counts, for the end of the page while the one at the top of the turn is out of view.</summary>
    public Keyed AtEnd(Row.Head head) => new("going", (head.Start, head.Step, head.Open, talk.Session.Quiet, Called(head.Step)), () =>
    {
        var line = Going(head, counts: false);
        line.Margin = new(0, Space(Gap.Block), 0, 0);
        return line;
    });

    /// <summary>`正在工作 · 35 秒 · 运行 2 条命令 · 正在运行 git log`, the clock running, or what the agent calls its thinking where its steps are in view under it or there is
    /// none to name; whom the call waits for comes after it.</summary>
    private string Running(Row.Head head, bool counts)
    {
        var took = Format.Dur(Math.Max(0, Format.NowMs() - head.Start));
        var (step, waits) = head.Step switch
        {
            { Line: Line.Tool tool } call => (Said(tool, Live(call)).Words, tool.Asks.Length > 0),
            { Line: Line.Subagent one } => ($"{one.Label} {SubagentLine.Words(talk, one)}", false),
            _ => ("", false),
        };
        // A call that waits for approval is what it is at, whatever it thought before.
        var heading = waits ? "" : talk.Preview?.Heading ?? head.Heading ?? "";
        string[] rest = head.Open == true && heading.Length > 0 ? [heading] : [counts ? head.Stats : "", step.Length > 0 ? step : heading];
        return string.Join(" · ", rest.Prepend(L.Text($"正在工作 · {took}")).Where(s => s.Length > 0));
    }

    /// <summary>What work that was handed out came to, one line until it is opened. Opened, the line names the work: what it says is right under it.</summary>
    private StackPanel HandedBack(int seq, Line.HandedBack back) => Fold($"back {seq}", () => Parts.Row(6, 1, new Avatars(run.Root, back.People, 16, 3),
        Parts.Text(opened.Contains($"back {seq}") ? L.Text($"{back.Who}：{back.Title}") : back.Brief, Face.Note, Theme.Dim)), back.Brief,
        () => Parts.Column(8, Markdown(back.Text, Theme.Ink), View.Dispatched.Item(back.Id) is { } item ? Parts.Link(L.Text("打开这件活"), () => run.Open(item)) : null));

    // MARK: Calls

    /// <summary>The newest frame of a call that still runs: a title the agent filled in later, its output so far. One that waits to be approved has
    /// none: its frames say it runs.</summary>
    private Json Live(Piece? call) => call is { Line: Line.Tool { Runs: true, Asks: "" } } ? talk.Preview?.Tools[call.Event.Data["callId"].Str] ?? Json.Null : Json.Null;

    /// <summary>What of that frame words the call's line. Its output changes ten times a second, and is followed in its own place (<see cref="RunningOutput"/>).</summary>
    private Json Called(Piece? call) => Live(call) is { IsNull: false } live ? Json.Of(("verb", live["verb"]), ("what", live["what"]), ("input", live["input"])) : Json.Null;

    private static Line.Tool Said(Line.Tool tool, Json live) => live.IsNull || tool.Board ? tool : new(tool.Said.With("verb", live["verb"]).With("what", live["what"]).With("mono", live["mono"]));

    private FrameworkElement Activity(Row.Activity row)
    {
        if (row.Calls is [var one]) return Piece(one);
        if (row.Open is not { } open) return List(row);
        var line = Parts.FoldLine(Parts.Text(row.Summary, Face.Note, Theme.Faint), row.Summary, open, () => run.Set(talk, row.Id, !open));
        if (!open) return line;
        var calls = List(row);
        calls.Margin = new(Inset, 0, 0, 0);
        return Parts.Column(4, line, calls);
    }

    private StackPanel List(Row.Activity row)
    {
        // Just opened, and the view that brings them is on its way.
        if (row.Calls.Count == 0) return Parts.Column(0, Parts.Text(L.Text("正在读取…"), Face.Note, Theme.Faint));
        var hidden = opened.Contains($"calls {row.Id}") || row.Calls.Count <= Calls + Slack ? 0 : row.Calls.Count - Calls;
        var list = Parts.Column(4);
        void Fill()
        {
            list.Children.Clear();
            if (hidden > 0) list.Children.Add(Parts.Link(L.Text($"显示更早的 {hidden} 次调用"), () => { opened.Add($"calls {row.Id}"); hidden = 0; Fill(); }));
            foreach (var call in row.Calls.Skip(hidden)) list.Children.Add(Piece(call));
        }
        Fill();
        return list;
    }

    /// <summary>A call of one of Janus's own tools, which the line says whole.</summary>
    private static Grid Board(Line.Tool tool)
    {
        var ink = tool.State == Line.Tool.States.Failed || tool.Asks.Length > 0 ? Theme.You : Theme.Faint;
        var words = Parts.Text(string.Join(" · ", new[] { tool.What, tool.Asks.Length > 0 ? tool.Asks : tool.Badge?.Text, tool.More }.Where(s => !string.IsNullOrEmpty(s))), Face.Note, ink, wrap: true);
        var mark = Marks.Of(tool.Icon, ink);
        (mark.Margin, mark.VerticalAlignment, mark.MinHeight) = (new(Inset - 1, 0, 0, 0), VerticalAlignment.Top, 20);
        return Parts.Row(6, 1, mark, words);
    }

    private StackPanel Tool(Piece call, Line.Tool recorded)
    {
        var live = Live(call);
        var tool = Said(recorded, live);
        var failed = tool.State == Line.Tool.States.Failed;
        var data = call.Event.Data;
        var diffs = View.Diffs(call.Event.Seq);
        var typed = live["input"].Str is { Length: > 0 } sent ? sent : data["input"].Truthy ? data["input"].Str : call.Event.Text;
        FrameworkElement Words()
        {
            var ink = failed ? Theme.You : tool.Runs ? Theme.Ink : Theme.Dim;
            var ended = tool.Asks.Length > 0 ? Parts.Text(tool.Asks, Face.Note, Theme.You)
                : tool.Badge is { } badge ? Parts.Text(badge.Text, Face.Note, badge.Tone == Tone.Red ? Theme.You : Theme.Faint) : null;
            var line = Parts.Line(6, tool.Verb.Length == 0 ? null : Parts.Text(tool.Verb, Face.Note, failed ? Theme.You : Theme.Faint), Narrow(Parts.Text(tool.What, tool.Mono ? Face.MonoText : Face.Note, ink)),
                tool is { Since: { } since, Asks: "" } ? Parts.Ticking(() => Format.Dur(Math.Max(0, Format.NowMs() - since)), Face.Note, Theme.Faint) : null,
                diffs.Count == 0 ? null : FileLine.Counts(diffs.Sum(d => d.Added), diffs.Sum(d => d.Removed)), ended,
                tool.More.Length == 0 ? null : Parts.Text(tool.More, Face.Note, Theme.Faint));
            return Told(line, typed);
        }
        OutputTail? Tail() => OutputTail.Of(Live(call)["tail"]) ?? recorded.Tail;
        // A long call only once it is opened: its output runs to many kilobytes.
        string Output() => Live(call)["output"].String ?? data["full"]["output"].String ?? data["output"].Str;
        // What a running call writes goes on under its line.
        FrameworkElement Follows(Func<object?> of, Func<UIElement?> draw) => recorded.Runs ? new RunningPart(talk, of, draw) : new ContentControl { Content = draw(), IsTabStop = false, HorizontalContentAlignment = HorizontalAlignment.Stretch };

        // What it changed is in view; what it was given and gave back, once the person asks.
        var (key, folded) = ($"call {call.Event.Seq}", $"shut {call.Event.Seq}");
        var column = Parts.Column(4);
        void Turn(bool open)
        {
            _ = open ? opened.Add(key) : opened.Remove(key);
            _ = open ? opened.Remove(folded) : opened.Add(folded);
            Lay();
        }
        void Lay()
        {
            var open = diffs.Count > 0 ? !opened.Contains(folded) : opened.Contains(key);
            column.Children.Clear();
            column.Children.Add(Parts.FoldLine(Words(), tool.Words, open, () =>
            {
                Turn(!open);
                (column.Children[0] as Microsoft.UI.Xaml.Controls.Control)?.Focus(FocusState.Programmatic);
            }));
            var under = !open ? diffs.Count > 0 || !recorded.Runs && recorded.Tail is null ? null : Follows(Tail, () => Tail() is { } tail ? ToolOutput.Tail(tail, () => Turn(true)) : null)
                : Parts.Column(8, diffs.Count > 0 ? ToolOutput.Changes(diffs, View.Workdir, $"all {call.Event.Seq}", opened)
                    : Follows(Output, () => ToolOutput.Whole(live["input"].Str.Length > 0 ? typed : data["full"]["input"].String ?? typed, Output(), recorded, effects)),
                    // What it would have changed does not say why it did not.
                    failed && diffs.Count > 0 && (Output().Length > 0 || recorded.Cut.Count > 0) ? ToolOutput.Whole("", Output(), recorded, effects) : null,
                    tool.Files.Count == 0 ? null : Named(tool.Files));
            if (under is null) return;
            under.Margin = new(Inset, 0, 0, 6);
            column.Children.Add(under);
        }
        Lay();
        return column;
    }

    /// <summary>The files a call named, each a click from being read.</summary>
    private Flow Named(Many<Line.Tool.File> files)
    {
        var named = new Flow();
        foreach (var file in files)
        {
            var link = Parts.Link(file.Label, () => { if (DocLink.To(View.Workdir, file.Path) is { } to) beside.Follow(to); });
            ToolTipService.SetToolTip(link, Format.Path(file.Path));
            named.Children.Add(link);
        }
        return named;
    }

    /// <summary>So that what stands after it stays in view.</summary>
    private static TextBlock Narrow(TextBlock text)
    {
        text.MaxWidth = 420;
        return text;
    }

    // MARK: One event

    /// <summary>Whose conversation this is.</summary>
    private Person Own => run.With(talk.Target).Person;

    private FrameworkElement Piece(Piece piece)
    {
        var (e, line) = piece;
        var data = e.Data;
        switch (line)
        {
            case Line.Divider(var when, var where, var images) when e.Opens && View.Task:
                var goal = SaidBubble.Of(run, new(View.Goal, images, "", View.GoalBy));
                ToolTipService.SetToolTip(goal, string.Join('\n', [when, .. where]));
                return goal;
            case Line.Divider(var text, var under, var images):
                var across = Parts.Column(4, [Across(text), .. under.Select(u => Centered(Parts.Text(u, Face.Fine, Theme.Faint, wrap: true))), images.Count == 0 ? null : SaidBubble.Pictures(run, images)]);
                across.HorizontalAlignment = HorizontalAlignment.Stretch;
                return across;
            case Line.Attempt(var title, var git, var prompt):
                return Parts.Column(6, Across(title), git is null ? null : Parts.Text(git, Face.Fine, Theme.Faint, wrap: true), Fold($"prompt {e.Seq}", prompt, () => new CodeBox(effects, data["prompt"].Str)));
            case Line.Note(var text, var tone):
                return Note(text, tone);
            case Line.Prompt(var label, var hint):
                return Fold($"prompt {e.Seq}", $"{label} · {hint}", () => new CodeBox(effects, data["prompt"].Str));
            case Line.Bubbles(var items):
                return Parts.Column(8, [.. items.Select(b => SaidBubble.Of(run, b))]);
            case Line.Act(var act):
                return shown.Act($"act {e.Seq}", act);
            case Line.Asked(var asked):
                return AskedView.Of(run, talk, asked, run.Who(asked.By), shown);
            case Line.Submitted(var submitted):
                return shown.Submitted(submitted, Own);
            case Line.Found(var found):
                return shown.Found(found, Own);
            case Line.Merged(var brought):
                return shown.Brought(brought);
            case Line.Thought(var label):
                return Fold($"thought {e.Seq}", label, () =>
                {
                    var thought = Parts.Text(data["text"].Str.Trim(), Face.Note, Theme.Dim, wrap: true);
                    (thought.FontStyle, thought.IsTextSelectionEnabled) = (Windows.UI.Text.FontStyle.Italic, true);
                    return thought;
                });
            case Line.Tool { Board: true } tool:
                return Board(tool);
            case Line.Tool tool:
                return Tool(piece, tool);
            case Line.Subagent one:
                // The page of a consolidation has no panel.
                return SubagentLine.Of(talk, one, one.Opens && View.Consolidation is null ? () => run.Open(one) : null);
            case Line.Proposal proposal:
                return new ProposalCard(run, proposal);
            case Line.Artifact(var page):
                return new ArtifactCard(run, page);
            case Line.Dispatched given when View.Dispatched.Item(given.Id) is { } item:
                return DispatchedCard.Of(run, item);
            case Line.HandedBack { Asks: { } asked } back:
                return AskedView.Of(run, talk, asked, back.People is [var first, ..] ? first : run.Who(asked.By), shown);
            case Line.HandedBack back:
                return HandedBack(e.Seq, back);
            default:
                return e.Says ? Markdown(data["text"].Str.Trim(), Theme.Ink) : new Border();
        }
    }

    /// <summary>Something that happened, in a line: louder only when it went wrong.</summary>
    private static TextBlock Note(string text, Tone? tone)
    {
        var note = Parts.Text(text, Face.Note, tone == Tone.Red ? Theme.You : Theme.Faint, wrap: true);
        note.IsTextSelectionEnabled = true;
        return note;
    }

    /// <summary>Words with a rule on each side: something that happened to the whole conversation.</summary>
    private static Grid Across(string text)
    {
        static Border Rule() => new() { Height = 1, Background = Theme.Line, VerticalAlignment = VerticalAlignment.Center };
        var across = Parts.Row(12, 0, Rule(), Centered(Parts.Text(text, Face.Note, Theme.Dim, wrap: true)), Rule());
        across.ColumnDefinitions[1].MaxWidth = 520;
        across.ColumnDefinitions[2].Width = new(1, GridUnitType.Star);
        return across;
    }

    private static TextBlock Centered(TextBlock text)
    {
        text.TextAlignment = TextAlignment.Center;
        return text;
    }

    private StackPanel Fold(string key, string words, Func<UIElement> inside) => Fold(key, () => Parts.Text(words, Face.Note, Theme.Faint), words, inside);

    private StackPanel Fold(string key, Func<FrameworkElement> line, string words, Func<UIElement> inside) =>
        Parts.Fold(line, words, opened.Contains(key), open => _ = open ? opened.Add(key) : opened.Remove(key), inside);

    // MARK: Words and files

    private MarkdownView Markdown(string text, Brush ink)
    {
        var view = new MarkdownView(effects, ink, beside: beside);
        view.Show(text);
        return view;
    }

    /// <summary>What someone wrote; a long one in brief until the person wants all of it (<paramref name="whole"/>).</summary>
    private StackPanel Words(int id, string text, Brush ink, bool? whole) =>
        Parts.Column(4, Markdown(text, ink), whole is { } all ? Parts.Link(all ? L.Text("收起") : L.Text("显示全文"), () => run.Set(talk, id, !all)) : null);

    private StackPanel Edits(Row.Edits edits)
    {
        var head = Parts.Row(8, -1, Parts.Text(L.Text($"改了 {edits.Files.Count} 个文件"), Face.Note, Theme.Dim), FileLine.Counts(edits.Files.Sum(f => f.Added), edits.Files.Sum(f => f.Removed)),
            // The page of a consolidation has no panel.
            View.Consolidation is null ? Parts.Link(L.Text("看改动"), () => run.ShowChanges()) : null);
        head.Padding = new(0, 4, 0, 6);
        var list = Parts.Column(0);
        void Fill()
        {
            list.Children.Clear();
            var all = opened.Contains($"files {edits.Id}");
            foreach (var file in all ? edits.Files : edits.Files.Take(Files))
            {
                var path = Inside(file.Path);
                var line = Fold($"file {edits.Id} {file.Path}", () => Told(FileLine.Of(path, file.Added, file.Removed), Format.Path(file.Path)), FileLine.Said(path, file.Added, file.Removed), () => Parts.Column(6, [.. file.Edits.SelectMany(e => new UIElement?[] { Code.Lines(e), ToolOutput.LeftOut(e.Rest) })]));
                list.Children.Add(new Border { Child = line, Padding = new(0, 4, 0, 4), BorderBrush = Theme.Line, BorderThickness = new(0, 1, 0, 0) });
            }
            if (!all && edits.Files.Count > Files)
                list.Children.Add(Parts.Link(L.Text($"还有 {edits.Files.Count - Files} 个"), () => { opened.Add($"files {edits.Id}"); Fill(); }));
        }
        Fill();
        return Parts.Column(0, head, list);
    }

    /// <summary>A path as from the folder the work is in.</summary>
    private string Inside(string path) => Format.Path(CallDiff.In(path, View.Workdir));

    /// <summary><paramref name="line"/>, with the whole of what it cuts short in a tip.</summary>
    private static T Told<T>(T line, string whole) where T : FrameworkElement
    {
        ToolTipService.SetToolTip(line, whole);
        return line;
    }
}
