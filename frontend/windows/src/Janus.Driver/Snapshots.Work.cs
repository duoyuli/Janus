using Janus.Base;
using Janus.Design;
using Janus.Markdown;
using Janus.Session;
using Janus.State;
using Janus.Wire;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Media;
using Windows.ApplicationModel.DataTransfer;
using Windows.Storage;

namespace Janus.Driver;

/// <summary>The commands and the state of what is worked on: something started, a project made, a conversation.</summary>
public sealed partial class Snapshots
{
    /// <summary>What can be done to a whole task.</summary>
    private static readonly string[] Allowed = ["pause", "resume", "cancel", "start"];

    /// <summary>Whether <paramref name="name"/> is one of them; done if so.</summary>
    private async Task<bool> Work(AppStores stores, string name, string arg)
    {
        var (root, start) = (stores.Root, stores.Start);
        var (first, rest) = Cut(arg, ' ');
        switch (name)
        {
            case "start-project": start.PickProject(arg == "loose" ? null : arg); break;
            case "start-who": if (Who.Of(Json.Parse(arg)) is { } who) start.PickWho(who); break;
            case "start-control": start.PickControl(first, rest); break;
            case "start-carry": start.Carry = arg != "off"; break;
            case "start-text": start.Text = arg; break;
            case "start-go": await start.Start(); break;
            case "new-project": root.Show(new NewProjectSheet()); break;
            case "draft": if (stores.Records.Shown?.Shown.FirstOrDefault(t => t.Target.Key == first) is { } to) to.Draft = rest; break;
            // The sidebar has a row with the same title, and the window a 「更多」 of its own.
            case "click-bar": await Buttons.Click(Buttons.Everything(window).OfType<SessionBar>().FirstOrDefault() ?? throw new InvalidOperationException("no title on screen"), arg); break;
            case "page": if (stores.Records.Shown is { } run) Page(run, arg); break;
            case "focus": Composing(arg).Focus(FocusState.Keyboard); await Task.Delay(50); break;
            case "type": Composing().Focus(FocusState.Programmatic); await Task.Delay(50); await Letters(arg); break;
            case "press": await Press(first, rest); break;
            case "paste": await Paste(arg); break;
            case "point": await Rest(arg); break;
            case "mouse-on": await Hand.Click(window, Written(arg)); break;
            case "mouse-beside": await Hand.Click(window, Up<OneLine>(Written(arg)), 0.98); break;
            case "wheel": await Wheel(int.Parse(first, System.Globalization.CultureInfo.InvariantCulture), rest); break;
            default: return Steward(stores.Steward, name, arg);
        }
        return true;
    }

    /// <summary>What shows beside the conversation: `page subtask:T1`, `member:lead`, `changes`, `plan`, `files`, `audit`, `work:&lt;id&gt;` (what the chat handed out), `subagent:&lt;id&gt;` (one of its agent's own, by a line it has); `replay:3` shows the page as it was at event 3; `full` gives it the page or puts it back; anything
    /// else closes it.</summary>
    private static void Page(RecordModel run, string arg)
    {
        var (what, id) = Cut(arg, ':');
        PanelTab? tab = what switch
        {
            "subtask" => new PanelTab.Subtask(id),
            "member" => new PanelTab.Member(id),
            "changes" => new PanelTab.Changes(),
            "plan" => new PanelTab.Plan(),
            "files" => new PanelTab.Files(),
            "audit" => new PanelTab.Audit(),
            "work" when run.View.Dispatched.Item(id) is { } work => new PanelTab.Work(id, work.Owner),
            "subagent" when Subagents(run).FirstOrDefault(s => s.Id == id) is { } one => new PanelTab.Subagent(id, one.Name, null),
            _ => null,
        };
        if (what == "replay") run.GoTo(int.Parse(id, System.Globalization.CultureInfo.InvariantCulture));
        else if (what == "full") run.Panel.Full = !run.Panel.Full;
        else if (tab is null) run.Panel.Close();
        else run.Panel.Show(tab);
    }

    /// <summary>The lines of subagents in the conversation with the lead.</summary>
    private static IEnumerable<Line.Subagent> Subagents(RecordModel run) => run.Lead.Rows.OfType<Row.Item>().Select(i => i.Piece.Line).OfType<Line.Subagent>();

    private static Json Told(RecordModel run) => Json.List(Subagents(run).Select(s => Json.Of(("id", s.Id), ("name", s.Name), ("state", s.State.ToString().ToLowerInvariant()), ("words", SubagentLine.Words(run.Lead, s)),
        ("badge", s.Badge?.Text), ("took", s.Took), ("said", s.Said), ("opens", s.Opens))));

    /// <summary>The panel's part as `page` names it.</summary>
    private static string? Name(PanelTab? tab) => tab switch
    {
        PanelTab.Subtask(var id) => $"subtask:{id}",
        PanelTab.Member(var id) => $"member:{id}",
        PanelTab.Work(var id, _) => $"work:{id}",
        PanelTab.Subagent(var id, _, _) => $"subagent:{id}",
        PanelTab other => other.GetType().Name.ToLowerInvariant(),
        null => null,
    };

    /// <summary>The conversation on screen with <paramref name="target"/> (`member:lead`, `subtask:T1`).</summary>
    private ConversationView ViewOf(string target) =>
        Buttons.Everything(window).OfType<ConversationView>().FirstOrDefault(v => v.Talk.Target.Key == target) ?? throw new InvalidOperationException($"no conversation {target} on screen");

    private T Seen<T>() where T : FrameworkElement => Buttons.Everything(window).OfType<T>().FirstOrDefault() ?? throw new InvalidOperationException($"no {typeof(T).Name} on screen");

    /// <summary>Where a message is written: the first on the page, or in the conversation <paramref name="session"/>. A question over it has a field of its own, which comes before.</summary>
    private TextBox Composing(string session = "") =>
        Buttons.Everything(session.Length == 0 ? Seen<Composer>() : Buttons.Everything(ViewOf(session)).OfType<Composer>().First()).OfType<TextBox>().First();

    /// <summary>`press return|shift-return|command-return|command-backspace|escape|command-return-held|command-backspace-held [member:lead|subtask:&lt;id&gt;]` in the composer, the first on the page or that conversation's: `command` is Ctrl here.</summary>
    private async Task Press(string key, string session)
    {
        const ushort enter = 0x0D, back = 0x08, escape = 0x1B, shift = 0x10, control = 0x11;
        Composing(session).Focus(FocusState.Programmatic);
        await Task.Delay(50);
        var pressed = key == "escape" ? escape : key.StartsWith("command-backspace", StringComparison.Ordinal) ? back : enter;
        ushort[] with = key == "shift-return" ? [shift] : key.StartsWith("command-", StringComparison.Ordinal) ? [control] : [];
        if (key.EndsWith("-held", StringComparison.Ordinal)) await Hand.Hold(window, pressed, with);
        else await Hand.Press(window, pressed, with);
        await Task.Delay(200);
    }

    /// <summary>`paste &lt;path&gt;`: the file copied in File Explorer, and Ctrl+V in the composer. It is this computer's own clipboard: no other way tries what the keys do.</summary>
    private async Task Paste(string path)
    {
        var copied = new DataPackage();
        copied.SetStorageItems([await StorageFile.GetFileFromPathAsync(path)]);
        Clipboard.SetContent(copied);
        Composing().Focus(FocusState.Programmatic);
        await Task.Delay(50);
        await Hand.Press(window, 0x56, Control);
        await Task.Delay(500);
    }

    /// <summary>`wheel &lt;n&gt; [code|beside]`: with the pointer on the conversation, on the last code in it that is in view, or on the conversation in the panel.</summary>
    private async Task Wheel(int notches, string where)
    {
        var talk = where == "beside" ? Buttons.Everything(window).OfType<Transcript>().Last() : Seen<Transcript>();
        double Middle(FrameworkElement e) => e.TransformToVisual(talk).TransformPoint(new(0, e.ActualHeight / 2)).Y;
        var on = where == "code" ? Buttons.Everything(talk).OfType<CodeBox>().LastOrDefault(c => Middle(c) > 0 && Middle(c) < talk.ActualHeight) ?? throw new InvalidOperationException("no code in view") : (FrameworkElement)talk;
        await Hand.Point(window, on);
        await Hand.Wheel(notches);
        // The view runs on for a moment.
        await Task.Delay(700);
    }

    /// <summary>`point &lt;words&gt;`: the pointer rests on those words in the conversation until what is said of them shows. It presses there too, which does nothing to
    /// words: on the machines that run the tests no window is told that a pointer moved, only that it was pressed (run 52255753127).</summary>
    private async Task Rest(string words)
    {
        var felt = false;
        // Where a picture of the screen puts it: moved later, what is said would go.
        window.AppWindow.Move(new(0, 0));
        var talk = Seen<Transcript>();
        // Not one scrolled out of view.
        bool Shows(FrameworkElement e)
        {
            var at = e.TransformToVisual(talk).TransformBounds(new(0, 0, e.ActualWidth, e.ActualHeight));
            return at is { Width: > 0, Height: > 0 } && at.Top >= 0 && at.Bottom <= talk.ActualHeight && at.Left >= 0 && at.Right <= talk.ActualWidth;
        }
        for (var turn = 0; turn < 4; turn++)
        {
            var on = Buttons.Everything(talk).OfType<TextBlock>().LastOrDefault(t => t.Text == words && Shows(t)) ?? throw new InvalidOperationException($"no words 「{words}」 in the conversation");
            on.PointerEntered += (_, _) => felt = true;
            await Hand.Click(window, on);
            for (var waited = 0; waited < 20; waited++)
            {
                await Task.Delay(100);
                if (!VisualTreeHelper.GetOpenPopupsForXamlRoot(window.Page.XamlRoot).Any(p => p.Child is ToolTip)) continue;
                await Task.Delay(200);
                return;
            }
        }
        throw new InvalidOperationException(felt ? $"nothing is said of 「{words}」" : $"the pointer did not reach 「{words}」: {Hand.Whereabouts()}");
    }

    /// <summary>The last words in the conversation that begin so.</summary>
    private TextBlock Written(string words) =>
        Buttons.Everything(Seen<Transcript>()).OfType<TextBlock>().LastOrDefault(t => t.Text.StartsWith(words, StringComparison.Ordinal)) ?? throw new InvalidOperationException($"no words 「{words}」 in the conversation");

    private static T Up<T>(DependencyObject of) where T : DependencyObject
    {
        for (var at = of; at is not null; at = VisualTreeHelper.GetParent(at))
            if (at is T found) return found;
        throw new InvalidOperationException($"not in a {typeof(T).Name}");
    }

    // MARK: State

    private static Json Start(StartStore start) => Json.Of(
        ("project", start.Project?.Id), ("who", start.Who?.Json ?? Json.Null), ("text", start.Text), ("images", Strings(start.Images.Select(i => i.Name))), ("controls", Strings((start.Draft?.Controls ?? []).Select(c => c.Label))),
        ("place", start.Draft?.Place?.Line), ("carry", start.Carry), ("uncommitted", start.Draft?.Uncommitted?.Line), ("warnings", Strings(start.Draft?.Warnings ?? [])),
        ("problems", Strings((start.Draft?.Problems ?? []).Select(p => p.Text))), ("hindrance", start.Hindrance), ("suggestions", Offered(start.Suggestions)));

    private static Json Offered(SuggestionList list) => Json.List(list.Rows.Select(r => Json.Of(("label", r.Label), ("detail", r.Detail), ("group", r.Group), ("from", r.From))));

    private Json Run(RecordModel? run)
    {
        if (run is null) return Json.Null;
        var view = run.View;
        var talks = Buttons.Everything(window).OfType<Transcript>().ToList();
        var team = TeamView.Of(view);
        return Json.Of(
            ("id", run.Id), ("loaded", run.Loaded), ("live", run.Live), ("chat", view.Chat), ("status", view.Status), ("title", view.Title), ("titleRoom", Math.Round(Buttons.Everything(window).OfType<SessionBar>().SelectMany(Buttons.Everything).OfType<Button>().FirstOrDefault(b => AutomationProperties.GetName(b) == view.Title)?.ActualWidth ?? 0)), ("project", run.Project?.Name), ("label", view.Label.Text), ("failure", run.Failure?.Json ?? Json.Null),
            ("panel", Name(run.Panel.Open)), ("panelFull", run.Panel.Full), ("mentions", Json.List(view.Mentions.Select(m => (Json)m))), ("shown", run.Lead.Jump?.Row), ("onScreen", Strings(Buttons.Everything(window).OfType<ConversationView>().Select(v => v.Talk.Target.Key))),
            ("delivery", Bench.Told(run.Delivery)), ("changes", run.Reviews.Shown?.Path), ("edited", Strings(run.Reviews.Changes.Edited.Select(f => f.Path))),
            ("resumeNote", view.ResumeNote), ("pauseNote", view.PauseNote?.Json ?? Json.Null), ("tokenNote", view.TokenNote),
            ("quota", Json.List(run.OutOfQuota.Select(q => Json.Of(("key", q.Wait.Key), ("title", q.Wait.Title), ("line", q.Wait.Line), ("resets", q.Wait.Resets), ("goOn", q.GoOn), ("always", q.Always))))),
            ("paused", team.Paused), ("allowed", Json.Of([.. Allowed.Select(a => (a, (Json)team.May(a)))])),
            ("members", Json.List(team.Members.Select(m => Json.Of(("id", m.Id), ("pill", m.Pill.Text), ("line", m.Line), ("stats", m.Stats))))),
            ("subtasks", Json.List(team.Subtasks.Select(t => Json.Of(("id", t.Id), ("pill", t.Pill.Text), ("member", t.Member), ("attempts", t.Tries.Count), ("attemptLabel", t.AttemptLabel))))),
            ("replay", run.Replay), ("audit", run.Audit is var log && !log.Loaded ? Json.Null : Json.Of(("events", log.Events.Count), ("rows", Json.List(log.Rows.Select(e => (Json)e.Seq))), ("category", log.Category), ("subtask", log.Subtask), ("actor", log.Actor),
                ("open", log.Selected), ("ok", log.Rules.Ok), ("line", log.Rules.Text))),
            ("conversations", Json.Of([.. run.Shown.Select(t => (t.Target.Key, Talk(run, t)))])), ("note", view.Note), ("dispatched", Handed(run)),
            ("subagents", Told(run)), ("subagent", run.Subagent is not { } did ? Json.Null : Json.Of(("loaded", did.Loaded), ("said", did.View.LastSaid), ("subagents", Told(did)),
                ("tabs", Strings((run.Panel.Open as PanelTab.Subagent)?.Way.Select(s => s.Name) ?? [])), ("rows", Json.List(did.Lead.Rows.Select(Row))))),
            ("lastReply", Strings(Reader.Read(view.LastSaid).Select(Named))),
            ("conversation", Reading(talks.FirstOrDefault())), ("beside", Reading(talks.Skip(1).LastOrDefault())));

        static Json Reading(Transcript? talk) => talk is null ? Json.Null : Json.Of(("following", talk.Following), ("below", talk.Below), ("top", talk.Top), ("made", talk.Made), ("going", talk.Going),
            ("laid", Json.List(Buttons.Everything(talk).OfType<TextBlock>().Where(t => t.Text.Length > 0).Select(t => At(t, talk)))));

        // Where words are drawn, and whether they are cut short.
        static Json At(TextBlock words, Transcript talk)
        {
            var at = words.TransformToVisual(talk).TransformPoint(default);
            return Json.Of(("text", words.Text), ("left", Math.Round(at.X, 1)), ("right", Math.Round(at.X + words.ActualWidth, 1)), ("top", Math.Round(at.Y, 1)), ("cut", words.IsTextTrimmed));
        }
    }

    private static Json Talk(RecordModel run, Conversation talk)
    {
        var (offered, resources) = (talk.Suggestions.Now, talk.Asked?.ToString().ToLowerInvariant());
        return Json.Of(
            ("rows", Json.List(talk.Rows.Select(Row))), ("working", talk.Session.Working), ("quiet", talk.Session.Quiet?.Text), ("draft", talk.Draft), ("images", Strings(talk.Images.Select(i => i.Name))), ("preview", talk.Preview?.Text),
            ("requests", Json.List(talk.Waiting.Select(w => Json.Of(("key", w.Card.Key), ("kind", w.Card.Json["kind"]), ("title", w.Card.Title), ("open", run.Asks.Open(w.Card)), ("of", w.Card.Of?.Id))))),
            ("placeholder", talk.Session.Mode.Placeholder), ("enabled", talk.Session.Mode.Enabled), ("buttons", Strings(talk.Session.Mode.Buttons.Select(b => b.Label))),
            ("suggestions", Offered(talk.Suggestions)), ("ghost", offered?.Ghost), ("suggestNote", offered?.Note), ("blocked", offered?.Blocked),
            ("janus", resources), ("resources", resources is null ? Json.Null : talk.Resources.Value?[resources] ?? Json.Null), ("retract", talk.Session.Retract?.Id),
            ("background", talk.Session.Background is { } running ? Json.Of(("title", running.Title), ("commands", Json.List(running.Commands.Select(r =>
                Json.Of(("id", r.Id), ("command", r.Text), ("canStop", r.CanStop), ("output", talk.Preview?.Background[r.Id].Str ?? "")))))) : Json.Null),
            ("onTheirWay", Strings(talk.OnTheirWay.Select(p => p.Text))), ("pending", Json.List(talk.OnTheirWay.Select(p => Json.Of(("text", p.Text), ("label", p.Label), ("images", p.Images.Count), ("acts", Strings(p.Acts.Select(a => a.Label))))))),
            ("bubbles", Json.List(talk.Rows.OfType<Row.Item>().Select(i => i.Piece.Line).OfType<Line.Bubbles>().SelectMany(b => b.Items).Select(b => Json.Of(("text", b.Text), ("via", b.Via), ("by", b.By?.Line), ("images", b.Images.Count))))),
            ("controls", Strings(talk.Session.Controls.Select(c => c.Label))));
    }

    /// <summary>A row under the names the Mac's state has for it.</summary>
    private static Json Row(Row row) => row switch
    {
        Row.Section s => Json.Of(("kind", "section"), ("type", s.Opening.Event.Type)),
        Row.Item { Piece: { Line: Line.Dispatched d, Event.Seq: var seq } } => Json.Of(("kind", "dispatched"), ("seq", seq), ("work", d.Id)),
        Row.Item { Piece: { Line: Line.HandedBack h, Event.Seq: var seq } } => Json.Of(("kind", "handedBack"), ("seq", seq), ("work", h.Id), ("line", h.Brief), ("text", h.Text), ("drawn", Drawn(null, h.Asks, null, null, null))),
        Row.Item i => Json.Of(("kind", "item"), ("type", i.Piece.Event.Type), ("seq", i.Piece.Event.Seq), ("drawn", i.Piece.Line switch
        {
            Line.Act(var act) => Drawn(act, null, null, null, null),
            Line.Asked(var asked) => Drawn(null, asked, null, null, null),
            Line.Submitted(var submitted) => Drawn(null, null, submitted, null, null),
            Line.Found(var found) => Drawn(null, null, null, found, null),
            Line.Merged(var brought) => Drawn(null, null, null, null, brought),
            _ => Json.Null,
        })),
        Row.Head h => Json.Of(("kind", "head"), ("id", h.Id), ("member", h.Member), ("open", Opened(h.Open)), ("running", h.Running), ("stats", h.Stats), ("summary", h.Summary), ("heading", h.Heading)),
        Row.Activity a => Json.Of(("kind", "activity"), ("id", a.Id), ("calls", a.Calls.Count), ("open", Opened(a.Open))),
        Row.Older o => Json.Of(("kind", "older"), ("count", o.Count)),
        Row.Text t => Json.Of(("kind", t.Reply ? "reply" : "text"), ("id", t.Id), ("text", t.Words), ("said", t.Spoken?.At)),
        Row.Edits e => Json.Of(("kind", "edits"), ("files", Json.List(e.Files.Select(f => Json.Of(("path", f.Path), ("added", f.Added), ("removed", f.Removed)))))),
        Row.Post p => Json.Of(("kind", "post"), ("id", p.Id), ("title", p.News.Title), ("subtask", p.News.Subtask), ("progress", p.News.Progress), ("drawn", Drawn(p.News.Act, p.News.Asked, p.News.Submitted, p.News.Found, p.News.Brought))),
        _ => Json.Null,
    };

    /// <summary>What was done with a collaboration tool, in words: its line or its card's title, and who settled a question with what.</summary>
    private static Json Drawn(Shown.Act? act, Shown.Asked? asked, Shown.Submitted? submitted, Shown.Found? found, Shown.Brought? brought) =>
        act is not null ? Json.Of(("act", act.Words))
            : asked is not null ? Json.Of(("asked", asked.Line), ("code", asked.Code), ("state", asked.State.Text), ("answer", asked.Answer), ("you", asked.You))
            : submitted is not null ? Json.Of(("submitted", submitted.Title), ("text", submitted.Text))
            : found is not null ? Json.Of(("found", found.Title), ("issues", Strings(found.Issues.Select(i => i.Text))), ("still", found.Still), ("resolved", found.Resolved))
            : brought is not null ? Json.Of(("merged", brought.Title), ("undo", brought.Undo)) : Json.Null;

    /// <summary>What a chat handed out, and the piece in its panel.</summary>
    private static Json Handed(RecordModel run) => Json.Of(("from", run.View.From?.Id), ("line", run.View.Dispatched.Line), ("waitingLine", run.View.Dispatched.WaitingLine), ("waiting", run.View.Dispatched.Waiting),
        ("items", Json.List(run.View.Dispatched.Items.Select(i => Json.Of(("id", i.Id), ("title", i.Title), ("who", i.Who), ("to", i.To), ("place", i.Place), ("state", i.State.Text), ("detail", i.Detail), ("waiting", i.Waiting), ("canStop", i.CanStop))))),
        ("open", run.Work is not { } work ? Json.Null : Json.Of(("id", work.Id), ("loaded", work.Loaded), ("panel", Name(work.Panel.Open)), ("changes", work.Reviews.Shown?.Path),
            ("conversations", Json.Of([.. work.Shown.Select(t => (t.Target.Key, Talk(work, t)))])))));

    private static Json Opened(bool? open) => open is { } yes ? yes : Json.Null;

    /// <summary>A block by its kind; a table with its header, code with its language.</summary>
    private static string Named(Block block) => block switch
    {
        Block.Heading h => $"heading{h.Level}",
        Block.Paragraph => "para",
        Block.List l => l.From is null ? "list" : "ordered",
        Block.Code c => "code:" + c.Language,
        Block.Diagram => "diagram",
        Block.Quote => "quote",
        Block.Table t => "table:" + string.Join(',', t.Head.Select(cell => string.Concat(cell.Select(s => s.Text)))),
        _ => "rule",
    };
}
