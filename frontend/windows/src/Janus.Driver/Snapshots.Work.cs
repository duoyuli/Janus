using Janus.Base;
using Janus.Design;
using Janus.Markdown;
using Janus.Session;
using Janus.State;
using Janus.Wire;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;

namespace Janus.Driver;

/// <summary>The commands and the state of what is worked on: something started, a project made, a conversation.</summary>
public sealed partial class Snapshots
{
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
            case "type": Composing().Focus(FocusState.Programmatic); await Task.Delay(50); Hand.Type(window, arg); await Task.Delay(200); break;
            case "press": await Press(arg); break;
            case "wheel": await Wheel(int.Parse(first, System.Globalization.CultureInfo.InvariantCulture), rest == "code"); break;
            default: return false;
        }
        return true;
    }

    private T Seen<T>() where T : FrameworkElement => Buttons.Everything(window).OfType<T>().FirstOrDefault() ?? throw new InvalidOperationException($"no {typeof(T).Name} on screen");

    private TextBox Composing() => Buttons.Everything(Seen<Composer>()).OfType<TextBox>().First();

    /// <summary>`press return|shift-return|command-return|escape` in the composer: `command` is Ctrl here.</summary>
    private async Task Press(string key)
    {
        const ushort enter = 0x0D, escape = 0x1B, shift = 0x10, control = 0x11;
        Composing().Focus(FocusState.Programmatic);
        await Task.Delay(50);
        Hand.Press(window, key == "escape" ? escape : enter, key == "shift-return" ? shift : key == "command-return" ? control : null);
        await Task.Delay(200);
    }

    /// <summary>`wheel &lt;n&gt; [code]`: with the pointer on the conversation, or on the last code in it that is in view.</summary>
    private async Task Wheel(int notches, bool onCode)
    {
        var talk = Seen<Transcript>();
        double Middle(FrameworkElement e) => e.TransformToVisual(talk).TransformPoint(new(0, e.ActualHeight / 2)).Y;
        var on = onCode ? Buttons.Everything(talk).OfType<CodeBox>().LastOrDefault(c => Middle(c) > 0 && Middle(c) < talk.ActualHeight) ?? throw new InvalidOperationException("no code in view") : (FrameworkElement)talk;
        await Hand.Point(window, on);
        await Hand.Wheel(notches);
        // The view runs on for a moment.
        await Task.Delay(700);
    }

    // MARK: State

    private static Json Start(StartStore start) => Json.Of(
        ("project", start.Project?.Id), ("who", start.Who?.Json ?? Json.Null), ("text", start.Text), ("controls", Strings((start.Draft?.Controls ?? []).Select(c => c.Label))),
        ("place", start.Draft?.Place?.Line), ("carry", start.Carry), ("uncommitted", start.Draft?.Uncommitted?.Line), ("warnings", Strings(start.Draft?.Warnings ?? [])),
        ("problems", Strings((start.Draft?.Problems ?? []).Select(p => p.Text))), ("hindrance", start.Hindrance));

    private Json Run(RecordModel? run)
    {
        if (run is null) return Json.Null;
        var view = run.View;
        var talk = Buttons.Everything(window).OfType<Transcript>().FirstOrDefault();
        return Json.Of(
            ("id", run.Id), ("loaded", run.Loaded), ("live", run.Live), ("chat", view.Chat), ("status", view.Status), ("title", view.Title), ("label", view.Label.Text), ("failure", run.Failure?.Json ?? Json.Null),
            ("conversations", Json.Of([.. run.Shown.Select(t => (t.Target.Key, Talk(t)))])),
            ("lastReply", Strings(Reader.Read(view.LastSaid).Select(Named))),
            ("conversation", talk is null ? Json.Null : Json.Of(("following", talk.Following), ("below", talk.Below), ("top", talk.Top), ("made", talk.Made))));
    }

    private static Json Talk(Conversation talk) => Json.Of(
        ("rows", Json.List(talk.Rows.Select(Row))), ("working", talk.Session.Working), ("quiet", talk.Session.Quiet?.Text), ("draft", talk.Draft), ("preview", talk.Preview?.Text),
        ("placeholder", talk.Session.Mode.Placeholder), ("enabled", talk.Session.Mode.Enabled), ("buttons", Strings(talk.Session.Mode.Buttons.Select(b => b.Label))),
        ("controls", Strings(talk.Session.Controls.Select(c => c.Label))));

    /// <summary>A row under the names the Mac's state has for it.</summary>
    private static Json Row(Row row) => row switch
    {
        Row.Section s => Json.Of(("kind", "section"), ("type", s.Opening.Event.Type)),
        Row.Item i => Json.Of(("kind", "item"), ("type", i.Piece.Event.Type), ("seq", i.Piece.Event.Seq)),
        Row.Head h => Json.Of(("kind", "head"), ("id", h.Id), ("member", h.Member), ("open", Opened(h.Open)), ("running", h.Running), ("stats", h.Stats), ("summary", h.Summary)),
        Row.Activity a => Json.Of(("kind", "activity"), ("id", a.Id), ("calls", a.Calls.Count), ("open", Opened(a.Open))),
        Row.Text t => Json.Of(("kind", t.Reply ? "reply" : "text"), ("id", t.Id), ("text", t.Words)),
        Row.Edits e => Json.Of(("kind", "edits"), ("files", Json.List(e.Files.Select(f => Json.Of(("path", f.Path), ("added", f.Added), ("removed", f.Removed)))))),
        Row.Post p => Json.Of(("kind", "post"), ("id", p.Id), ("title", p.Title)),
        _ => Json.Null,
    };

    private static Json Opened(bool? open) => open is { } yes ? yes : Json.Null;

    /// <summary>A block by its kind; a table with its header, code with its language.</summary>
    private static string Named(Block block) => block switch
    {
        Block.Heading h => $"heading{h.Level}",
        Block.Paragraph => "para",
        Block.List l => l.From is null ? "list" : "ordered",
        Block.Code c => "code:" + c.Language,
        Block.Quote => "quote",
        Block.Table t => "table:" + string.Join(',', t.Head.Select(cell => string.Concat(cell.Select(s => s.Text)))),
        _ => "rule",
    };
}
