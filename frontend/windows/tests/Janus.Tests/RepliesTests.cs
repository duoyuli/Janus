using System.Runtime.CompilerServices;
using Janus.Base;
using Janus.State;
using Janus.Wire;

namespace Janus.Tests;

/// <summary>What the service really answers (`backend/testdata/replies.json`, which its own tests keep as it is), read as the app reads it. The Mac app's
/// `RepliesTests` read the same file.</summary>
public sealed class RepliesTests
{
    private static readonly Json Replies = Json.Parse(File.ReadAllBytes(Path.Combine(Here(), "..", "..", "..", "..", "backend", "testdata", "replies.json")));

    private static string Here([CallerFilePath] string path = "") => Path.GetDirectoryName(path)!;

    [Fact]
    public void What_is_set_up_and_the_sidebar()
    {
        var setup = new Setup(Replies["setup"]);
        Assert.Equal(["lead", "m1", "项目主控"], setup.Employees.Select(e => e.Name).Order(StringComparer.Ordinal));
        Assert.Equal("project-hub", setup.Employees.Single(e => e.Fixed).Id);
        Assert.Equal([("notes", "笔记", "Fake"), ("ws", "ws", "Fake")], setup.Projects.Select(p => (p.Id, p.Name, p.WhoName)).Order());
        Assert.All(setup.Employees, e => Assert.Equal(e.Json["fixed"], (Json)e.Fixed));
        Assert.Equal([true, false], setup.Groups.Select(g => g.Fixed));
        Assert.Equal(new ProjectHub("project-hub", "说要什么，它派人做并核对", "和项目主控聊"), setup.ProjectHub);
        var fake = new One(One.Kind.Agent, "fake");
        Assert.All(setup.Projects, p => Assert.Equal(fake, p.Who));
        Assert.Equal(fake, setup.DefaultWho);

        var sidebar = new SidebarView(Replies["sidebar"]);
        Assert.Equal(["笔记", "ws"], sidebar.Projects.Select(p => p.Name));
        var chat = sidebar.Projects[0].Records.Single();
        Assert.Equal(("chat", Owner.Solo, "会话中", Tone.Blue, 1, "等你审批"), (chat.Id, chat.Owner, chat.Label.Text, chat.Label.Tone, chat.Waiting, chat.Time));
        Assert.Equal(["lead", "m1"], sidebar.Projects[1].Records.Single().People.Select(p => p.Name));
        Assert.Contains("等你", sidebar.ByState.Select(g => g.Name));

        var list = sidebar.GetStarted;
        Assert.Equal(("开始使用 Janus", "3 / 4"), (list?.Title, list?.Count));
        Assert.Equal([true, true, true, false], list!.Steps.Select(s => s.Done));
        Assert.Equal((true, new GetStarted.Go.Record("goal", Owner.Run)), (list.Steps[3].Next, list.Steps[3].To));
        Assert.Equal(("", null), (list.Steps[0].Note, list.Steps[0].To));
    }

    [Fact]
    public void What_starting_would_do()
    {
        var one = new StartDraft(Replies["draftForOne"]);
        Assert.Equal(("/work/chats/notes", null, "模式：ask"), (one.Place?.Folder, one.Place?.Branch, one.Controls.Single().Label));
        Assert.Single(one.Warnings);
        var team = new StartDraft(Replies["draftForTeam"]);
        Assert.NotNull(team.Place?.Branch);
        Assert.Equal((false, true), (one.Place?.Copy, team.Place?.Copy));
        Assert.Equal((true, true, false), (one.TakesOthers, team.TakesOthers, new StartDraft(Replies["draftForProjectHub"]).TakesOthers));
        Assert.Equal((0, 0), (team.Controls.Count, team.Problems.Count));
    }

    [Fact]
    public void A_chat_with_its_reply_and_one_that_waits()
    {
        var view = new RecordView(Replies["chat"]);
        Assert.Equal((true, true, "running", "/work/chats/notes"), (view.Chat, view.Live, view.Status, view.Workdir));
        var chat = new Conversation(SessionTarget.Lead);
        chat.Take(view);
        Assert.Collection(chat.Rows,
            row => Assert.IsType<Line.Divider>(Assert.IsType<Row.Section>(row).Opening.Line),
            row => Assert.StartsWith("记一笔", Assert.IsType<Line.Bubbles>(Assert.IsType<Row.Item>(row).Piece.Line).Items.Single().Text, StringComparison.Ordinal),
            row => Assert.Equal((false, "改 1 个文件"), (Assert.IsType<Row.Head>(row).Open, ((Row.Head)row).Stats)),
            row => Assert.Equal(Tone.Amber, Assert.IsType<Line.Note>(Assert.IsType<Row.Item>(row).Piece.Line).Tone),
            row => Assert.Equal(("回复：记一笔 [notice] [write todo.md]", true), (Assert.IsType<Row.Text>(row).Words, ((Row.Text)row).Reply)),
            row => Assert.IsType<Line.Note>(Assert.IsType<Row.Item>(row).Piece.Line));
        Assert.Equal(("回复：记一笔 [notice] [write todo.md]", true, Mode.Act.Message), (view.LastSaid, chat.Session.Mode.Enabled, chat.Session.Mode.Buttons.Single().Act));

        var waiting = new RecordView(Replies["chatWaiting"]).Session(SessionTarget.Lead);
        Assert.Equal((1, true), (waiting.Requests.Count, waiting.Busy));
        Assert.Equal([Mode.Act.Interrupt, Mode.Act.Message], waiting.Mode.Buttons.Select(b => b.Act));
    }

    [Fact]
    public void A_chat_in_a_copy()
    {
        var view = new RecordView(Replies["chatInCopy"]);
        Assert.Equal(("在副本里改", "2 个文件还在副本里，没进 main"), (view.Note, view.LeftInCopy));
        Assert.True(new Changes(Replies["chatInCopy"]) is { OfChat: true, Diffs: [{ OfRun: true }] });
        var direct = new RecordView(Replies["chat"]);
        Assert.Equal((null, null), (direct.Note, direct.LeftInCopy));

        var row = new RecordRow(Replies["rowInCopy"]);
        Assert.Equal(2, row.InCopy?.Files);
        Assert.EndsWith("\n2 个文件还在副本里，没进 main", row.InCopy?.Hint, StringComparison.Ordinal);
        Assert.All(new SidebarView(Replies["sidebar"]).All, r => Assert.Null(r.InCopy));
    }

    [Fact]
    public void A_chat_that_handed_work_out_and_that_work()
    {
        var view = new RecordView(Replies["chatDispatching"]);
        var (asks, item) = (view.Dispatched.Items[0], view.Dispatched.Items[1]);
        Assert.Equal(("写说明", "等你审批", true, true), (asks.Title, asks.State.Text, asks.Waiting, asks.CanStop));
        Assert.Equal(("改 CSV 导出", "Fake", Owner.Solo, "还没合并", "改了 1 个文件", false, false), (item.Title, item.Who, item.Owner, item.State.Text, item.Detail, item.Waiting, item.CanStop));
        Assert.Equal(("1 件等你", null), (view.Dispatched.Lines, view.From));
        // What it asks is answered at the work, by the key it has there.
        var talk = new Conversation(SessionTarget.Lead);
        talk.Take(view);
        var card = Assert.Single(talk.Waiting).Card;
        Assert.Equal((asks.Id, Owner.Solo, "写说明", "Fake", true), (card.Of!.Id, card.Of.Owner, card.Of.Title, card.Of.By.Name, card.Answerable));
        Assert.Equal(card.Key, $"{asks.Id}/{card.Actions[0].Body["key"].Str}");
        Assert.Equal(300, Assert.Single(view.Diffs(card)).Lines.Count);
        Assert.NotNull(view.Note);
        var lines = Row.All(view.Session(SessionTarget.Lead).Rows, view, new Dictionary<int, bool>()).OfType<Row.Item>().Select(r => r.Piece.Line).ToList();
        Assert.Contains(new Line.Dispatched(item.Id), lines);
        Assert.Equal("派给 Fake", item.To);
        Assert.Contains(lines.OfType<Line.HandedBack>(), b => (b.Id, b.Who, b.Title, b.Brief, b.Text, b.Asks) == (item.Id, "Fake", item.Title, "Fake 交回「改 CSV 导出」：改好了。", "改好了。\n\n测试都过了。", null));
        // What it did to that work, what it brought to a branch, and the request it left to the person, answered on that request's own card.
        Assert.Contains(lines.OfType<Line.Act>(), a => a.What.Said == "表头也要" && a.What.Spans.Any(s => s.Open == new Shown.Place.Record(item.Id, Owner.Solo)));
        var merged = Assert.Single(lines.OfType<Line.Merged>()).What;
        Assert.Equal(("项目主控合并到了 main", "改了 2 个文件"), (merged.Title, merged.Files));
        Assert.StartsWith("git revert ", merged.Undo, StringComparison.Ordinal);
        var left = Assert.Single(lines.OfType<Line.HandedBack>(), b => b.Asks is not null).Asks!;
        Assert.Equal(("#1", true, card), (left.Code, left.You, left.Card(view.Cards)));

        var chat = new RecordRow(Replies["rowDispatching"]);
        Assert.Equal((1, 0), (chat.Under!.Waiting, chat.Under.More));
        Assert.Equal([asks.Id, item.Id], chat.Under.Records.Select(r => r.Id));
        Assert.Equal(("等你审批", true), chat.End(folded: true));
        var entry = new InboxEntry(Replies["inbox"]["pending"][0]);
        Assert.Equal((new OpensAt(chat.Id, Owner.Solo), asks.Id), (entry.At, entry.Record));
        var work = new RecordView(Replies["chatDispatched"]);
        Assert.Equal((chat.Id, Owner.Solo, null), (work.From!.Id, work.From.Owner, work.GoalBy));
        var told = Row.All(work.Session(SessionTarget.Lead).Rows, work, new Dictionary<int, bool>()).OfType<Row.Item>().Select(r => r.Piece.Line).OfType<Line.Bubbles>().First().Items[0];
        Assert.Equal(("项目主控派给 Fake", "项目主控", true), (told.By!.Line, told.By.People.Single().Name, told.By.Back));
    }

    [Fact]
    public void A_teams_work()
    {
        var view = new RecordView(Replies["task"]);
        Assert.Equal((false, "delivered", "测试"), (view.Chat, view.Status, view.Goal));
        var rows = Row.All(view.Session(SessionTarget.Lead).Rows, view, new Dictionary<int, bool>());
        Assert.Contains(rows, r => r is Row.Post { News: { By: "m1", Submitted.Title: "交了 T1 的结果" } });
        Assert.NotEqual(Hue.Grey, view.Hue("m1"));
    }

    [Fact]
    public void How_a_row_stands_under_the_one_above_it()
    {
        static Row Post(string news, bool? whole = null) => new Row.Post(1, Gap.Loose, new(Json.Parse(news)), whole);
        Row said = new Row.Text(2, Gap.Block, "接着说", true, null);
        var head = new Row.Head(3, Gap.Round, "lead", true, 0, "", "", null, null);
        Row start = Post("""{"kind":"start","by":"m1"}"""), folded = Post("""{"kind":"result","by":"m1","submitted":{"title":"交了"}}""", false), open = Post("""{"kind":"result","by":"m1","submitted":{"title":"交了"}}""", true),
            told = Post("""{"kind":"note","by":"lead","act":{"icon":"stop.circle"}}"""), handed = Post("""{"kind":"dispatch","by":"lead"}""");
        // The lead's name is said again after someone else's news, not after its own.
        Assert.Equal(new(Gap.Round, true, false), said.Under(start));
        Assert.Equal(new(Gap.Block, false, false), said.Under(handed));
        Assert.Equal(new(Gap.Round, false, false), head.Under(start));
        // What it hands out goes without its name only right under its own turn's line.
        Assert.Equal(new(Gap.Block, false, true), handed.Under(head));
        Assert.Equal(new(Gap.Loose, false, false), handed.Under(start));
        Assert.Equal(new(Gap.Loose, false, false), handed.Under(head with { Member = "m1" }));
        // One line after another is a list; an opened result is none.
        Assert.Equal([Gap.Half, Gap.Half, Gap.Loose, Gap.Loose], new[] { folded.Under(start), told.Under(folded), open.Under(start), start.Under(open) }.Select(s => s.Gap));
        Assert.Equal(new(Gap.None, false, false), said.Under(null));
    }

    [Fact]
    public void What_a_turn_changed_comes_with_its_lines()
    {
        var view = new RecordView(Json.Parse("""{"diffs":{"4":[{"path":"/w/a.md","lines":[{"mark":"+","text":"一"}]},{"path":"/w/b.md","lines":[{"mark":"-","text":"二"}]}]},"sessions":{"member:lead":{"rows":[{"kind":"edits","id":9,"files":[{"path":"/w/b.md","added":0,"removed":1,"changes":[{"seq":4,"index":1},{"seq":8,"index":0}]}]}]}}} """));
        var edits = Assert.IsType<Row.Edits>(Assert.Single(Row.All(view.Session(SessionTarget.Lead).Rows, view, new Dictionary<int, bool>())));
        Assert.Equal([new("-", "二")], Assert.Single(Assert.Single(edits.Files).Edits).Lines);
        Assert.Equal(["/w/a.md", "/w/b.md"], view.Diffs(4).Select(d => d.Path));
        var call = new Line.Tool(Json.Parse("""{"open":[{"path":"/w/a.md","name":"a.md","line":3},{"path":"/w/b.md","name":"b.md"}]}"""));
        Assert.Equal(["a.md:3", "b.md"], call.Files.Select(f => f.Label));
    }

    [Fact]
    public void The_two_streams()
    {
        var live = LivePreview.Of(Replies["live"]["previews"]["member:lead"]);
        Assert.StartsWith("第 1 行", live?.Text, StringComparison.Ordinal);
        foreach (var (name, content) in Replies["notices"].Object)
        {
            var notice = StreamNotice.Of(new(name, content));
            Assert.True(name switch
            {
                "run" => notice is StreamNotice.Run { Id: "chat" },
                "event" => notice is StreamNotice.Event { RecordId: "chat" },
                _ => notice is StreamNotice.Thing { What: StreamNotice.Things.Projects },
            }, name);
        }
    }

    /// <summary>A newer service says more than this app knows: more fields, kinds of rows, lines and buttons it has no name for. Nothing of what it does know
    /// reads otherwise.</summary>
    [Fact]
    public void What_a_later_service_adds_changes_nothing()
    {
        var later = Later(Replies);
        Assert.NotEqual(Replies, later);
        Assert.Equal(Told(Replies), Told(later));
        Assert.Null(StreamNotice.Of(new("fromLater", Json.Null)));
    }

    private static Json Later(Json j)
    {
        if (j.Array.Count > 0)
        {
            var known = j.Array[0];
            var more = !known["gap"].IsNull ? Json.Of(("kind", "fromLater"), ("id", 9999)) : !known["act"].IsNull ? Json.Of(("act", "fromLater"), ("label", "?")) : null;
            return Json.List([.. j.Array.Select(Later), .. more is null ? Array.Empty<Json>() : [more]]);
        }
        return j.Object.Count == 0 ? j : Json.Map(j.Object.Select(f => KeyValuePair.Create(f.Key, Later(f.Value)))).With("fromLater", Json.Of(("x", 1)));
    }

    /// <summary>What the pages show of <paramref name="replies"/>.</summary>
    private static List<string> Told(Json replies)
    {
        List<string> told = [];
        var setup = new Setup(replies["setup"]);
        told.AddRange(setup.Employees.Select(e => $"{e.Id} {e.Name} {e.Duty} {e.Person} {e.Archived} {e.Unavailable}"));
        told.AddRange(setup.Projects.Select(p => $"{p.Id} {p.Name} {p.Path} {p.WhoName} {p.Problems.Count}"));
        var sidebar = new SidebarView(replies["sidebar"]);
        foreach (var group in sidebar.Projects.Concat(sidebar.ByState))
            told.AddRange(group.Records.Select(r => $"{group.Name} {group.Waiting} {group.Working} {group.More}: {r.Id} {r.Title} {r.Label} {r.Waiting} {r.Time} {r.People.Count}"));
        foreach (var draft in new[] { new StartDraft(replies["draftForOne"]), new StartDraft(replies["draftForTeam"]) })
            told.Add($"{draft.Place} {draft.Controls.Count} {draft.Warnings.Count} {draft.Problems.Count}");
        foreach (var view in new RecordView[] { new(replies["chat"]), new(replies["chatWaiting"]), new(replies["task"]) })
        {
            told.Add($"{view.Title} {view.Label} {view.Live} {view.LastSaid}");
            var session = view.Session(SessionTarget.Lead);
            told.Add($"{session.Mode.State} {session.Mode.Tone} {string.Join(',', session.Mode.Buttons)} {session.Mode.Placeholder} {session.Pending.Count} {session.ControlsState}");
            foreach (var row in Row.All(session.Rows, view, new Dictionary<int, bool>()))
                told.Add($"{row.Id} {row.Gap} " + row switch
                {
                    Row.Item i => $"{i.Piece.Line?.GetType().Name}",
                    Row.Head h => $"{h.Member} {h.Stats} {h.Summary} {h.Open}",
                    Row.Text t => t.Words,
                    Row.Post p => $"{p.News.By} {p.News.Title} {(p.Whole == false ? p.News.Brief : p.News.Text)}",
                    _ => row.GetType().Name,
                });
        }
        return told;
    }
}
