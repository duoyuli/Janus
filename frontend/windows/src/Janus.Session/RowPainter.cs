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
internal sealed class RowPainter(RecordModel run, Conversation talk, ISystemEffects effects)
{
    /// <summary>The newest calls of a group, drawn at first; one only a couple longer shows whole.</summary>
    private const int Calls = 6, Slack = 2;
    private const int Files = 4;
    /// <summary>Under a line that folds: where its words begin.</summary>
    private const double Inset = 15;

    /// <summary>What the person opened inside a row: a call, a thought, the rest of a list. A row drawn again keeps it.</summary>
    private readonly HashSet<string> opened = [];

    private RecordView View => run.View;

    /// <summary>The card of a request in the conversation.</summary>
    private AskCard? Asked(Piece piece) => View.Cards.FirstOrDefault(c => c.Seq == piece.Event.Seq);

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

    /// <summary><paramref name="row"/> to draw; <paramref name="first"/>: at the top of the conversation, with nothing above it.</summary>
    public Keyed Of(Row row, bool first)
    {
        // What the row shows besides itself, so that it is drawn again when that changes.
        object? beside = row switch
        {
            Row.Head head => (run.Who(head.Member), head.Running ? talk.Session.Quiet : null, Live(head.Step)),
            Row.Activity activity => new Many<Json>([.. activity.Calls.Select(Live)]),
            Row.Post post => PostView.Drawn(run, post.News),
            Row.Item { Piece.Line: Line.Request { Open: true } } item => (run.Live, Asked(item.Piece)),
            Row.Item { Piece.Line: Line.Proposal } => run.Root.StartsWork?.Recruits(run.Id),
            _ => null,
        };
        return new($"{row.Id}", (row, first, beside), () =>
        {
            var drawn = Draw(row);
            // What the view holds on to while rows above it change.
            drawn.CanBeScrollAnchor = true;
            drawn.Margin = new(0, first ? 0 : Space(row.Gap), 0, 0);
            return drawn;
        });
    }

    private FrameworkElement Draw(Row row) => row switch
    {
        Row.Section section => Parts.Column(6, [Piece(section.Opening), .. section.Injected.Select(Piece)]),
        Row.Item item => Piece(item.Piece),
        Row.Head head => Head(head),
        Row.Activity activity => Activity(activity),
        Row.Text text => Words(text.Id, text.Words, text.Reply ? Theme.Ink : Theme.Dim, text.Whole),
        Row.Edits edits => Edits(edits),
        Row.Post post => PostView.Of(run, post.News, effects, whole: post.Whole, turn: post.Whole is { } all ? () => run.Set(talk, post.Id, !all) : null),
        _ => new Border(),
    };

    // MARK: Who speaks, and what the turn did

    private Grid Speaker(string member)
    {
        var who = run.Who(member);
        return Parts.Row(8, 1, new Avatar(run.Root, who), Parts.Text(who.Name, Face.Note, Theme.Dim));
    }

    private StackPanel Head(Row.Head head)
    {
        FrameworkElement Line() => head.Running ? Parts.Ticking(() => Running(head), Face.Note, Theme.Dim) : Parts.Text(head.Summary, Face.Note, Theme.Faint);
        return Parts.Column(6, Speaker(head.Member),
            head.Open is { } open ? Parts.FoldLine(Line(), open ? L.Text("收起这一轮的工作过程") : L.Text("展开这一轮的工作过程"), open, () => run.Set(talk, head.Id, !open)) : head.Running ? Line() : null);
    }

    /// <summary>`正在工作 · 35 秒 · 运行 2 条命令 · 正在运行 git log`, the clock running; after a while without a word, that too.</summary>
    private string Running(Row.Head head)
    {
        var now = (DateTime.UtcNow - DateTime.UnixEpoch).TotalMilliseconds;
        var took = Format.Dur(Math.Max(0, now - head.Start));
        var step = head.Step is { Line: Line.Tool tool } call ? Said(tool, Live(call)).Words : "";
        return string.Join(" · ", new[] { L.Text($"正在工作 · {took}"), head.Stats, step, talk.Session.Quiet?.At(now) }.Where(s => !string.IsNullOrEmpty(s)));
    }

    // MARK: Calls

    /// <summary>The newest frame of a call that still runs: a title the agent filled in later, its output so far.</summary>
    private Json Live(Piece? call) => call is { Line: Line.Tool { Runs: true } } ? talk.Preview?.Tools[call.Event.Data["callId"].Str] ?? Json.Null : Json.Null;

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

    private StackPanel Tool(Piece call, Line.Tool recorded)
    {
        var live = Live(call);
        var tool = Said(recorded, live);
        var failed = tool.State == Line.Tool.States.Failed;
        var data = call.Event.Data;
        FrameworkElement Words()
        {
            var ink = failed ? Theme.You : tool.Runs ? Theme.Ink : Theme.Dim;
            var ended = tool.Asks.Length > 0 ? Parts.Text(tool.Asks, Face.Note, Theme.You)
                : tool.Badge is { } badge ? Parts.Text(badge.Text, Face.Note, badge.Tone == Tone.Red ? Theme.You : Theme.Faint) : null;
            return Parts.Line(6, tool.Board || tool.Verb.Length == 0 ? null : Parts.Text(tool.Verb, Face.Note, failed ? Theme.You : Theme.Faint), Narrow(Parts.Text(tool.What, tool.Mono ? Face.MonoText : Face.Note, ink)), ended,
                tool.More.Length == 0 ? null : Parts.Text(tool.More, Face.Note, Theme.Faint));
        }
        var fold = Fold($"call {call.Event.Seq}", Words, tool.Words, () =>
        {
            // A long call only once it is opened: its output runs to many kilobytes.
            var input = tool.Board ? Pretty(data["args"].IsNull ? data["input"] : data["args"]) : live["input"].Str is { Length: > 0 } typed ? typed
                : data["full"]["input"].String ?? (data["input"].Truthy ? data["input"].Str : call.Event.Text);
            var output = live["output"].String ?? data["full"]["output"].String ?? data["output"].Str;
            return Parts.Column(4, [new CodeBox(effects, output.Length == 0 ? input : $"{input}\n\n→ {output}"), .. tool.Cut.Select(c => Parts.Text(c, Face.Fine, Theme.Faint, wrap: true))]);
        });
        var so = tool.Runs ? live["output"].String ?? data["output"].Str : "";
        if (so.Length > 0) fold.Children.Add(Tail(so));
        return fold;
    }

    /// <summary>The last lines a running command wrote, as its terminal ends.</summary>
    private static Border Tail(string output)
    {
        const int shown = 16;
        var lines = output.TrimEnd().Split('\n');
        var text = Parts.Text(string.Join('\n', lines.TakeLast(shown)), Face.MonoText, Theme.Dim);
        text.IsTextSelectionEnabled = true;
        return new()
        {
            Child = Parts.Column(2, lines.Length > shown ? Parts.Text(L.Text("更早的输出没有显示"), Face.Fine, Theme.Faint) : null, text),
            Background = Theme.Up, CornerRadius = Radius.Field, Padding = new(10), Margin = new(Inset, 0, 0, 0),
        };
    }

    private static string Pretty(Json j) => System.Text.Encoding.UTF8.GetString(j.Utf8(pretty: true));

    /// <summary>So that what stands after it stays in view.</summary>
    private static TextBlock Narrow(TextBlock text)
    {
        text.MaxWidth = 420;
        return text;
    }

    // MARK: One event

    private FrameworkElement Piece(Piece piece)
    {
        var (e, line) = piece;
        var data = e.Data;
        switch (line)
        {
            case Line.Divider(_, _, var images) when e.Opens && !View.Chat:
                return Bubble(new(View.Goal, images, ""));
            case Line.Divider(var text, var under, var images):
                var across = Parts.Column(4, [Across(text), .. under.Select(u => Centered(Parts.Text(u, Face.Fine, Theme.Faint, wrap: true))), images.Count == 0 ? null : Pictures(images)]);
                across.HorizontalAlignment = HorizontalAlignment.Stretch;
                return across;
            case Line.Attempt(var title, var git, var prompt):
                return Parts.Column(6, Across(title), git is null ? null : Parts.Text(git, Face.Fine, Theme.Faint, wrap: true), Fold($"prompt {e.Seq}", prompt, () => new CodeBox(effects, data["prompt"].Str)));
            case Line.Note(var text, var tone):
                return Note(text, tone);
            case Line.Prompt(var label, var hint):
                return Fold($"prompt {e.Seq}", $"{label} · {hint}", () => new CodeBox(effects, data["prompt"].Str));
            case Line.Bubbles(var items):
                return Parts.Column(8, [.. items.Select(Bubble)]);
            case Line.Result(var title, var unresolved):
                return Parts.Column(6, [Fold($"result {e.Seq}", title, () => Markdown(data["summary"].Str, Theme.Ink)), .. unresolved.Select(u => Note(u, null))]);
            // Over the composer it is answered; where there is none to write in, right here.
            case Line.Request(_, true, _, _, var docked) when run.Live:
                return Note(docked, Tone.Amber);
            case Line.Request(_, true, _, _, _) when Asked(piece) is { } card:
                return new RequestCard(run.Asks, card, diffs: View.Diffs(card));
            case Line.Request(_, _, var text, var tone, _):
                return Note(text, tone);
            case Line.Thought(var label):
                return Fold($"thought {e.Seq}", label, () =>
                {
                    var thought = Parts.Text(data["text"].Str.Trim(), Face.Note, Theme.Dim, wrap: true);
                    (thought.FontStyle, thought.IsTextSelectionEnabled) = (Windows.UI.Text.FontStyle.Italic, true);
                    return thought;
                });
            case Line.Tool tool:
                return Tool(piece, tool);
            case Line.Proposal proposal:
                return new ProposalCard(run, proposal);
            case Line.Card(var title, var status):
                return new Border
                {
                    Child = Parts.Row(8, 0, Parts.Text(title, Face.Strong, wrap: true), Parts.Text(status, Face.Note, Theme.Faint)), Background = Theme.Up, CornerRadius = Radius.Pane, Padding = new(16, 12, 16, 12),
                };
            default:
                return e.Says ? Markdown(data["text"].Str.Trim(), Theme.Ink) : new Border();
        }
    }

    /// <summary>What the person said: at the right, on its own ground.</summary>
    private StackPanel Bubble(Line.Bubble said)
    {
        var words = Parts.Text(said.Text, wrap: true);
        (words.IsTextSelectionEnabled, words.LineHeight) = (true, Reading.LineHeight);
        var ground = new Border
        {
            Child = Parts.Column(8, said.Images.Count == 0 ? null : Pictures(said.Images), said.Text.Length == 0 ? null : words),
            Background = Theme.Said, CornerRadius = Radius.Box, Padding = new(14, 9, 14, 9), MaxWidth = 560, Margin = new(60, 0, 0, 0), HorizontalAlignment = HorizontalAlignment.Right,
        };
        var via = said.Via.Length == 0 ? null : Parts.Text(said.Via, Face.Fine, Theme.Faint);
        if (via is not null) via.HorizontalAlignment = HorizontalAlignment.Right;
        return Parts.Column(3, ground, via);
    }

    /// <summary>The pictures of a message, as the service keeps them.</summary>
    private Flow Pictures(Many<string> stored)
    {
        var pictures = new Flow();
        foreach (var image in stored) pictures.Children.Add(ImageFile.Thumb(() => run.Stored(image), L.Text($"图片 {System.IO.Path.GetFileName(image)}"), 96));
        return pictures;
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
        var view = new MarkdownView(effects, ink);
        view.Show(text);
        return view;
    }

    /// <summary>What someone wrote; a long one in brief until the person wants all of it (<paramref name="whole"/>).</summary>
    private StackPanel Words(int id, string text, Brush ink, bool? whole) =>
        Parts.Column(4, Markdown(text, ink), whole is { } all ? Parts.Link(all ? L.Text("收起") : L.Text("显示全文"), () => run.Set(talk, id, !all)) : null);

    private StackPanel Edits(Row.Edits edits)
    {
        var head = Parts.Row(8, -1, Parts.Text(L.Text($"改了 {edits.Files.Count} 个文件"), Face.Note, Theme.Dim), Counts(edits.Files.Sum(f => f.Added), edits.Files.Sum(f => f.Removed)));
        head.Padding = new(0, 4, 0, 6);
        var list = Parts.Column(0);
        void Fill()
        {
            list.Children.Clear();
            var all = opened.Contains($"files {edits.Id}");
            foreach (var file in all ? edits.Files : edits.Files.Take(Files))
            {
                var path = Parts.Text(Inside(file.Path), Face.MonoText);
                ToolTipService.SetToolTip(path, Format.Tilde(file.Path));
                var line = Parts.Row(8, 0, path, Counts(file.Added, file.Removed));
                (line.Padding, line.BorderBrush, line.BorderThickness) = (new(0, 6, 0, 6), Theme.Line, new(0, 1, 0, 0));
                list.Children.Add(line);
            }
            if (!all && edits.Files.Count > Files)
                list.Children.Add(Parts.Link(L.Text($"还有 {edits.Files.Count - Files} 个"), () => { opened.Add($"files {edits.Id}"); Fill(); }));
        }
        Fill();
        return Parts.Column(0, head, list);
    }

    /// <summary>A path as from the folder the work is in.</summary>
    private string Inside(string path) => View.Workdir is { Length: > 0 } home && path.StartsWith(home, StringComparison.OrdinalIgnoreCase) && path[home.Length..] is ['\\' or '/', .. var rest] ? rest : Format.Tilde(path);

    /// <summary>`+42 −10`, in the colors of a change.</summary>
    private static StackPanel Counts(int added, int removed) => Parts.Line(5, Parts.Text($"+{added}", Face.MonoText, Theme.Add), Parts.Text($"−{removed}", Face.MonoText, Theme.Del));
}
