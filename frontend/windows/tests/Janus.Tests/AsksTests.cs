using Janus.Base;
using Janus.State;
using Janus.Wire;
using static Janus.Tests.OneThread;

namespace Janus.Tests;

/// <summary>What the person answers an agent's requests with: the server says where each value goes and what is needed first.</summary>
public sealed class AsksTests
{
    private static readonly AskCard Question = new(Json.Parse("""
        {"kind":"question","key":"q","seq":3,"options":["测试","生产"],"recommend":"测试","answerable":true,
         "reply":{"body":{"type":"answer","key":"q","answer":"","note":""},"pick":"answer","text":"note","free":"answer","needs":[{"at":["answer"],"title":"回答"}]}}
        """));

    private static readonly AskCard Form = new(Json.Parse("""
        {"kind":"form","key":"f","seq":4,"answerable":true,
         "fields":[{"key":"name","title":"名字","required":true,"kind":"line"},{"key":"size","title":"大小","kind":"number"},
                   {"key":"env","title":"环境","kind":"choice","choices":[{"value":"a","label":"甲"},{"value":"b","label":"乙"}]},
                   {"key":"tags","title":"标签","kind":"multi","choices":[{"value":1,"label":"一"},{"value":2,"label":"二"}],"custom":{"key":"tags_custom","placeholder":"或者写下你自己的回答"}}],
         "reply":{"body":{"type":"input","key":"f","action":"accept","content":{}},"form":"content","needs":[{"at":["content","name"],"title":"名字"}]}}
        """));

    private static readonly AskCard Approval = new(Json.Parse("""
        {"kind":"approval","key":"a","seq":5,"answerable":true,"actions":[
          {"label":"允许一次","prominent":true,"body":{"type":"approve","option":"a1"}},
          {"label":"始终允许","disabled":true,"help":"有看不见的字符","body":{"type":"approve","option":"a2"}},
          {"label":"拒绝","deny":true,"body":{"type":"approve","option":"r1"}}]}
        """));

    private sealed class Record : IRecord
    {
        public List<Json> Sent { get; } = [];
        public TaskCompletionSource<bool>? Held { get; set; }
        public AppStore Root { get; } = new FakeService().Store();
        public string Path => "/api/runs/r";
        public string Folder => "";
        public (string Id, string Name)? Project => null;
        public Crew? CrewNow => null;
        public Speaker Who(string member) => new(new(member, member, Hue.Grey, false, null), false);
        public void OpenSession(SessionTarget session) { }
        public Action<int>? Audited => null;
        public Task<bool> Act(Json body)
        {
            Sent.Add(body);
            return Held?.Task ?? Task.FromResult(true);
        }
    }

    private static (Record, Asks) Opened(int seq = 10, Action<AskCard, string>? kept = null)
    {
        var record = new Record();
        var asks = new Asks(record, kept);
        asks.Show([Question, Form, Approval], seq);
        return (record, asks);
    }

    [Fact]
    public void An_option_goes_with_what_is_written_as_its_note() => Run(async () =>
    {
        var (record, asks) = Opened();
        asks.Note(Question, "  先别动数据库 \n");
        await asks.Answer(Question, "生产");
        Assert.Equal(Json.Parse("""{"type":"answer","key":"q","answer":"生产","note":"先别动数据库"}"""), record.Sent.Single());
    });

    [Fact]
    public void Without_an_option_what_is_written_is_the_answer_and_nothing_written_goes_nowhere() => Run(async () =>
    {
        var (record, asks) = Opened();
        asks.Note(Question, " \n ");
        await asks.Answer(Question);
        Assert.Empty(record.Sent);
        asks.Note(Question, "预发");
        await asks.Answer(Question);
        Assert.Equal(Json.Parse("""{"type":"answer","key":"q","answer":"预发","note":""}"""), record.Sent.Single());
    });

    [Fact]
    public void A_form_goes_once_what_it_needs_is_there_without_what_is_empty() => Run(async () =>
    {
        var (record, asks) = Opened();
        var (env, tags) = (Form.Fields[2], Form.Fields[3]);
        Assert.Equal(["名字"], asks.Missing(Form));
        await asks.Answer(Form);
        Assert.Empty(record.Sent);
        asks.Value(Form, "name", "账本");
        asks.Number(Form, "size", "1.5");
        asks.Pick(Form, env, env.Choices[0]);
        asks.Pick(Form, env, env.Choices[1]);
        asks.Pick(Form, tags, tags.Choices[0]);
        asks.Pick(Form, tags, tags.Choices[1]);
        asks.Pick(Form, tags, tags.Choices[0]);
        asks.Value(Form, "tags_custom", "");
        Assert.True(asks.Picked(Form, env, env.Choices[1]) && !asks.Picked(Form, env, env.Choices[0]));
        Assert.Empty(asks.Missing(Form));
        await asks.Answer(Form);
        Assert.Equal(Json.Parse("""{"name":"账本","size":1.5,"env":"b","tags":[2]}"""), record.Sent.Single()["content"]);
    });

    [Fact]
    public void A_choice_picked_again_is_taken_back_and_words_are_no_number() => Run(async () =>
    {
        var (record, asks) = Opened();
        var (env, tags) = (Form.Fields[2], Form.Fields[3]);
        asks.Value(Form, "name", "x");
        asks.Pick(Form, env, env.Choices[0]);
        asks.Pick(Form, env, env.Choices[0]);
        asks.Pick(Form, tags, tags.Choices[0]);
        asks.Pick(Form, tags, tags.Choices[0]);
        foreach (var typed in "12,很大,NaN,1e999".Split(',')) asks.Number(Form, "size", typed);
        await asks.Answer(Form);
        Assert.Equal(Json.Parse("""{"name":"x"}"""), record.Sent.Single()["content"]);
    });

    [Fact]
    public void Declined_a_form_goes_back_unfilled() => Run(async () =>
    {
        var (record, asks) = Opened();
        asks.Value(Form, "name", "写了一半");
        await asks.Refuse(Form, "decline");
        Assert.Equal(Json.Parse("""{"type":"input","key":"f","action":"decline","content":{}}"""), record.Sent.Single());
    });

    [Fact]
    public void An_answer_goes_once_and_shows_at_once_that_it_went() => Run(async () =>
    {
        var (record, asks) = Opened();
        List<string> told = [];
        asks.Changed += told.Add;
        record.Held = new();
        var first = asks.Choose(Approval, Approval.Actions[0]);
        Assert.True(asks.Sent(Approval) && !asks.Open(Approval));
        Assert.Equal([Asks.Sending], told);
        await asks.Choose(Approval, Approval.Actions[2]);
        // News of something else while it is on its way, and before what came of it is shown.
        asks.Show([Question, Form, Approval], 12);
        Assert.False(asks.Open(Approval));
        record.Held.SetResult(true);
        await first;
        Assert.False(asks.Open(Approval));
        Assert.Single(record.Sent);
        // The others can be answered meanwhile.
        Assert.True(asks.Open(Question));
        asks.Show([Question, Form], 13);
        Assert.False(asks.Sent(Approval));
    });

    [Fact]
    public void One_that_did_not_arrive_can_be_given_again_with_what_was_written() => Run(async () =>
    {
        var (record, asks) = Opened();
        asks.Note(Question, "预发");
        record.Held = new();
        record.Held.SetResult(false);
        await asks.Answer(Question);
        Assert.True(asks.Open(Question));
        Assert.Equal("预发", asks.Note(Question));
        // So can one that arrived and left its card there.
        record.Held = null;
        await asks.Answer(Question);
        Assert.False(asks.Open(Question));
        asks.Show([Question], 10);
        Assert.False(asks.Open(Question));
        asks.Show([Question], 11);
        Assert.True(asks.Open(Question));
    });

    [Fact]
    public void What_was_being_written_on_a_request_settled_elsewhere_is_kept_once()
    {
        List<(string, string)> kept = [];
        var (_, asks) = Opened(kept: (card, words) => kept.Add((card.Key, words)));
        asks.Note(Question, " 先别动数据库\n");
        asks.Value(Form, "name", "写到一半 ");
        asks.Value(Form, "env", "a");
        asks.Value(Form, "tags_custom", "自己的");
        asks.Show([Question, Form, Approval], 11);
        Assert.Empty(kept);
        asks.Show([], 12);
        asks.Show([], 13);
        Assert.Equal([("q", "先别动数据库"), ("f", "名字：写到一半\n标签：自己的")], kept);
        Assert.Equal("", asks.Note(Question));
    }

    [Fact]
    public void What_was_only_picked_or_went_with_an_answer_is_not() => Run(async () =>
    {
        List<string> kept = [];
        var (record, asks) = Opened(kept: (_, words) => kept.Add(words));
        asks.Value(Form, "env", "a");
        asks.Note(Question, "预发");
        await asks.Answer(Question);
        asks.Show([], 11);
        Assert.Empty(kept);

        // Its card goes before the reply to the answer comes.
        asks.Show([Question], 12);
        asks.Note(Question, "生产");
        record.Held = new();
        var answer = asks.Answer(Question);
        asks.Show([], 13);
        Assert.Empty(kept);
        record.Held.SetResult(true);
        await answer;
        Assert.Empty(kept);
    });

    [Fact]
    public void An_answer_that_came_to_a_settled_request_leaves_its_words() => Run(async () =>
    {
        List<string> kept = [];
        var (record, asks) = Opened(kept: (_, words) => kept.Add(words));
        asks.Note(Question, "预发");
        record.Held = new();
        var answer = asks.Answer(Question);
        asks.Show([], 11);
        record.Held.SetResult(false);
        await answer;
        Assert.Equal(["预发"], kept);
    });

    [Fact]
    public void Written_on_the_page_before_it_is_kept_on_this_one()
    {
        List<string> kept = [];
        var (_, was) = Opened();
        was.Note(Question, "预发");
        var asks = new Asks(was.Record, (_, words) => kept.Add(words));
        asks.TakeDrafts(was);
        asks.Show([], 11);
        Assert.Equal(["预发"], kept);
    }

    [Fact]
    public void What_the_server_says_cannot_be_answered_or_picked_does_not_go() => Run(async () =>
    {
        var (record, asks) = Opened();
        await asks.Choose(Approval, Approval.Actions[1]);
        var past = new AskCard(Question.Json.With("answerable", false));
        await asks.Answer(past, "测试");
        Assert.False(asks.AnswerDocked(Question, deny: false));
        Assert.Empty(record.Sent);
    });

    [Fact]
    public void The_keys_answer_an_approval_as_suggested_or_refuse_it() => Run(async () =>
    {
        var (record, asks) = Opened();
        Assert.True(asks.AnswerDocked(Approval, deny: true));
        await Until(() => record.Sent.Count == 1, "the answer");
        Assert.Equal("r1", record.Sent[0]["option"].Str);
        // It is on its way: the other key does not answer it again.
        Assert.False(asks.AnswerDocked(Approval, deny: false));
        var only = new AskCard(Json.Parse("""{"kind":"approval","key":"b","answerable":true,"actions":[{"label":"允许","body":{}}]}"""));
        Assert.False(asks.AnswerDocked(only, deny: true));
    });

    [Fact]
    public void An_edits_lines_of_a_kind_are_together_and_its_path_is_from_the_folder()
    {
        var diff = CallDiff.Of(Json.Parse("""{"path":"C:/账本/a/b.md","lines":[{"mark":" ","text":"一"},{"mark":"-","text":"二"},{"mark":"+","text":"三"},{"mark":"+","text":""}]}"""));
        Assert.Equal([(" ", " 一", [1]), ("-", "-二", [1]), ("+", "+三\n+", [1, 4])], diff.Blocks());
        Assert.Equal(0, diff.Gutter);
        Assert.Equal("a/b.md", diff.In(@"c:\账本\".Replace('\\', '/')));
        Assert.Equal("C:/账本/a/b.md", diff.In("C:/账"));
        Assert.Equal("C:/账本/a/b.md", diff.In(""));
    }

    private static readonly AskCard Plan = new(Json.Parse("""
        {"kind":"plan","key":"p","seq":6,"answerable":true,"text":"1. 加一行","actions":[
          {"label":"同意","prominent":true,"body":{"type":"approve","option":"yes"}},
          {"label":"不做","deny":true,"body":{"type":"approve","option":"no"}}],
         "reply":{"body":{"type":"approve","option":"no","allow":false,"note":""},"text":"note","needs":[{"at":["note"],"title":"要改什么"}]}}
        """));

    [Fact]
    public void A_plan_is_sent_back_only_with_what_to_change() => Run(async () =>
    {
        var (record, asks) = Opened();
        asks.Note(Plan, " \n");
        await asks.Answer(Plan);
        Assert.Empty(record.Sent);
        Assert.Equal(["要改什么"], asks.Missing(Plan));
        asks.Note(Plan, "先写测试 ");
        await asks.Answer(Plan);
        Assert.Equal(Json.Parse("""{"type":"approve","option":"no","allow":false,"note":"先写测试"}"""), record.Sent.Single());
    });

    [Fact]
    public void A_plan_is_approved_with_a_click_and_never_from_the_keyboard() => Run(async () =>
    {
        var (record, asks) = Opened();
        Assert.Equal(AskCard.Kinds.Plan, Plan.Kind);
        Assert.False(asks.AnswerDocked(Plan, deny: false) || asks.AnswerDocked(Plan, deny: true));
        await asks.Choose(Plan, Plan.Actions[0]);
        Assert.Equal(Json.Parse("""{"type":"approve","option":"yes"}"""), record.Sent.Single());
    });
}
