using Janus.Base;
using Janus.Wire;

namespace Janus.Tests;

/// <summary>What was done with the collaboration tools, as the server words it.</summary>
public sealed class ShownTests
{
    private static T Read<T>(string line) where T : Line => Assert.IsType<T>(Line.Of(Json.Parse(line)));

    [Fact]
    public void A_line_reads_with_the_places_in_it()
    {
        var act = Read<Line.Act>("""
            {"kind":"act","icon":"arrowshape.turn.up.right","spans":[{"text":"告诉「"},{"text":"改导出","open":{"kind":"record","id":"w1","owner":"solo"}},{"text":"」："}],
             "said":"表头也要","tail":"排在它这一轮后面","tone":"amber","body":{"kind":"text","text":"表头也要，旧文件不改"}}
            """).What;
        Assert.Equal(("告诉「改导出」：表头也要 · 排在它这一轮后面", true), (act.Words, act.Loud));
        Assert.Equal([null, new Shown.Place.Record("w1", Owner.Solo), null], act.Spans.Select(s => s.Open));
        Assert.Equal(new Shown.Act.Under.Text("表头也要，旧文件不改"), act.Body);
        var bare = Read<Line.Act>("""{"kind":"act","icon":"stop.circle","spans":[{"text":"停下"}]}""").What;
        Assert.Equal(("停下", false, null), (bare.Words, bare.Loud, bare.Body));
    }

    [Theory]
    [InlineData("""{"kind":"subtask","id":"T2"}""", typeof(Shown.Place.Subtask))]
    [InlineData("""{"kind":"issue","id":"I4"}""", typeof(Shown.Place.Issue))]
    [InlineData("""{"kind":"来自以后","id":"x"}""", null)]
    [InlineData("""{"kind":"record","id":""}""", null)]
    [InlineData("null", null)]
    public void A_place_this_app_does_not_know_is_only_words(string open, Type? place) => Assert.Equal(place, Shown.Place.Of(Json.Parse(open))?.GetType());

    [Fact]
    public void A_line_opens_to_what_was_changed_or_to_the_work_it_left()
    {
        var change = Shown.Act.Under.Of(Json.Parse("""{"kind":"change","parts":[{"label":"原来","text":"12 处"},{"label":"改成","text":"13 处"}]}"""));
        Assert.Equal([("原来", "12 处"), ("改成", "13 处")], Assert.IsType<Shown.Act.Under.Change>(change).Parts);
        var work = Shown.Act.Under.Of(Json.Parse("""
            {"kind":"work","title":"它派出去的 2 件还在做","items":[{"id":"w1","owner":"solo","title":"改导出","state":{"text":"干活中","tone":"blue"},"canStop":true},{"id":"w2","owner":"run","title":"对账"}]}
            """));
        Assert.Equal([("w1", Owner.Solo, true), ("w2", Owner.Run, false)], Assert.IsType<Shown.Act.Under.Work>(work).Items.Select(i => (i.Id, i.Owner, i.CanStop)));
        Assert.Null(Shown.Act.Under.Of(Json.Parse("""{"kind":"来自以后"}""")));
    }

    [Fact]
    public void A_question_is_answered_on_its_own_card_or_on_that_of_the_work_it_is_of()
    {
        static AskCard Card(string key, string of = "null") => new(Json.Parse($$"""{"key":"{{key}}","kind":"question","of":{{of}}}"""));
        const string work = """{"id":"w1","owner":"solo","title":"改导出"}""";
        var (own, ofWork, other) = (Card("q1"), Card("w1/q1", work), Card("w1/q2", work));
        var asked = Read<Line.Asked>("""{"kind":"asked","key":"q1","code":"#4","by":"lead","line":"方宁问你","you":true}""").What;
        Assert.Equal(own, asked.Card([other, own]));
        Assert.Equal(ofWork, asked.Card([other, ofWork]));
        Assert.Null(asked.Card([other]));
        // Where it says which record it is of, only that one's card: another's request may have the same key.
        var there = Read<Line.Asked>("""{"kind":"asked","key":"q1","line":"方宁问你","you":true,"from":[{"text":"来自 "},{"text":"改导出","open":{"kind":"record","id":"w1","owner":"solo"}}]}""").What;
        Assert.Equal(ofWork, there.Card([own, Card("w0/q1", work), ofWork]));
        // Settled, or from before requests had keys, it has none.
        Assert.Null(new Shown.Asked(Json.Parse("""{"key":"q1"}""")).Card([own]));
        Assert.Null(new Shown.Asked(Json.Parse("""{"you":true}""")).Card([Card("")]));
    }

    [Fact]
    public void How_a_question_was_answered_is_said_with_it()
    {
        var asked = Read<Line.Asked>("""
            {"kind":"asked","key":"q1","code":"#4","by":"researcher","line":"researcher 问你","text":"重试几次？","markdown":true,"options":["3 次","5 次"],"recommend":"3 次","came":"先问了负责人，它转出来",
             "from":[{"text":"来自「"},{"text":"登录页","open":{"kind":"record","id":"r_82","owner":"solo"}},{"text":"」"}],"state":{"text":"已回答","tone":"green"},"answer":"你回答：3 次","note":"以后可以改","you":false}
            """).What;
        Assert.Equal(("#4", "researcher 问你", "来自「登录页」", "先问了负责人，它转出来"), (asked.Code, asked.Line, Shown.Span.Words(asked.From), asked.Came));
        Assert.True(asked.Markdown);
        // An approval's words name a step as it is written.
        Assert.False(Read<Line.Asked>("""{"kind":"asked","text":"删掉 __old__"}""").What.Markdown);
        Assert.Equal((new Pill("已回答", Tone.Green), "你回答：3 次", "以后可以改", false), (asked.State, asked.Answer, asked.Note, asked.You));
    }

    [Fact]
    public void What_was_handed_in_found_and_brought_to_a_branch()
    {
        var given = Read<Line.Submitted>("""{"kind":"submitted","title":"交了 T1 的结果","again":"第 2 次","text":"好了","gaps":["缺口：没查日期"],"unchanged":"没有改：I4"}""").What;
        Assert.Equal(("交了 T1 的结果", "第 2 次", "好了", "没有改：I4", true), (given.Title, given.Again, given.Text, given.Unchanged, given.More));
        Assert.Equal(["缺口：没查日期"], given.Gaps);
        Assert.False(Read<Line.Submitted>("""{"kind":"submitted","title":"交了"}""").What.More);
        var found = Read<Line.Found>("""{"kind":"found","title":"挑出 1 个问题","tone":"amber","issues":[{"text":"漏了一处","detail":"依据：grep","pill":{"text":"没解决","tone":"amber"}}],"still":"之前的还在：I1","resolved":"确认已经解决：I2"}""").What;
        Assert.Equal((true, "", "漏了一处", "之前的还在：I1", "确认已经解决：I2"), (found.Loud, found.Issues.Single().Id, found.Issues.Single().Text, found.Still, found.Resolved));
        var brought = Read<Line.Merged>("""{"kind":"merged","title":"项目主控合并到了 main","files":"改了 14 个文件","work":[{"text":"登录页"}],"why":"测试都过了","undoLine":"想撤回，自己运行","undo":"git revert a1"}""").What;
        Assert.Equal(("项目主控合并到了 main", "改了 14 个文件", "登录页", "测试都过了", "git revert a1"), (brought.Title, brought.Files, Shown.Span.Words(brought.Work), brought.Why, brought.Undo));
    }

    [Fact]
    public void News_is_drawn_as_what_it_is()
    {
        static Post Read(string post) => new(Json.Parse(post));
        var merged = Read("""{"seq":1,"kind":"merged","by":"janus","brought":{"title":"合并到了 main","undoLine":"想撤回"}}""");
        Assert.Equal(("合并到了 main", "", null), (merged.Brought?.Title, merged.Brought?.Undo, merged.Act));
        var many = Read("""{"seq":3,"kind":"dispatch","progress":"做完 1/6","subtasks":[{"id":"T1"},{"id":"T6","folded":true,"again":"接着原来的会话"}]}""");
        Assert.Equal("做完 1/6", many.Progress);
        Assert.Equal([new Post.Piece("T1", "", "", false), new("T6", "", "接着原来的会话", true)], many.Subtasks);
        // One from before is its words.
        var old = Read("""{"seq":2,"kind":"result","by":"dev","title":"做完了 T1","text":"好了"}""");
        Assert.Equal((Post.Kinds.Note, "好了", null, null), (old.Kind, old.Text, old.Submitted, old.Asked));
        // Only what the server says is Markdown is drawn as it: a path or the person's own words are not.
        Assert.False(old.Markdown);
        Assert.True(Read("""{"seq":5,"kind":"rework","text":"- I1：漏了","markdown":true}""").Markdown);
    }

    [Fact]
    public void One_of_januss_own_calls_is_its_symbol_and_what_it_did()
    {
        var call = Read<Line.Tool>("""{"kind":"tool","board":true,"icon":"eye","what":"看了进展"}""");
        Assert.Equal((true, "eye", "看了进展"), (call.Board, call.Icon, call.Words));
    }

    [Fact]
    public void A_plan_is_told_from_any_other_question()
    {
        var asked = new Shown.Asked(Json.Parse("""{"key":"p","text":"1. 加一行","plan":true,"markdown":true,"you":true}"""));
        Assert.True(asked.Plan && asked.Markdown && asked.Text == "1. 加一行");
        Assert.False(new Shown.Asked(Json.Parse("""{"key":"q","text":"发不发？"}""")).Plan);
    }
}
