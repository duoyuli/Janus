using System.Net;
using Janus.Base;
using Janus.State;
using static Janus.Tests.OneThread;

namespace Janus.Tests;

/// <summary>What 招聘顾问 proposes in a chat, as the person ticks and changes it before anything is saved.</summary>
public sealed class ProposalTests
{
    private const string Path = "/api/chats/c1/proposal";
    private const string Four = """
        {"proposal":7,"groups":[{"title":"电商","employees":["1","2"]},{"title":"未分组","employees":["3","4"]}],"employees":[
         {"n":"1","name":"店长","duty":"统筹","group":"电商","lead":true,"prompt":"你负责。","existing":false,"change":null},
         {"n":"2","name":"文案","duty":"写文案","group":"电商","prompt":"写。","existing":true,"change":null},
         {"n":"3","name":"客服","duty":"答问题","prompt":"新。","change":{"id":"kf","summary":"改了指令","fields":["instructions"],"was":{"prompt":"旧。"} } },
         {"n":"4","name":"旧人","change":{"id":"old","summary":"已经删除","fields":["duty"],"was":null} } ]}
        """;

    private static void With(Func<AppStore, FakeService, Task> test) => Run(async () =>
    {
        var service = new FakeService();
        service.Says("/api/setup", """{"agents":[{"id":"off","phase":"failed"},{"id":"claude","phase":"ok"}],"defaultWho":{"agent":"claude"},"employees":[{"id":"w","name":"文案"}],"projects":[],"presets":[]}""");
        service.Says(Path, Four);
        var root = service.Store();
        await root.LoadSetup();
        await test(root, service);
    });

    private static async Task<ProposalDraft> Opened(AppStore root, string? edit = null)
    {
        await root.OpenProposal("c1", 7, edit);
        return Assert.IsType<ProposalSheet>(root.Sheet).Draft;
    }

    [Fact]
    public void Names_taken_and_people_gone_start_unticked() => With(async (root, _) =>
    {
        var draft = await Opened(root);
        Assert.Equal(["1", "3"], draft.Picks);
        Assert.Equal(("claude", true, true), (draft.Agent, draft.AnyChange, draft.AnyNew));
        Assert.Equal(("旧。", null), (ProposalDraft.WasPrompt(draft.Employees[2]), ProposalDraft.WasPrompt(draft.Employees[3])));
        Assert.True(ProposalDraft.Gone(draft.Employees[3]) && !ProposalDraft.Gone(draft.Employees[0]) && root.Named(" 文案 ") && !root.Named("店长"));
    });

    [Fact]
    public void What_is_ticked_and_changed_is_what_is_saved() => With(async (root, service) =>
    {
        var draft = await Opened(root, edit: "1");
        Assert.True(draft.Editing("1") && !draft.Edited(draft.Employees[0]));
        draft.Put("1", "name", "掌柜");
        draft.Pick("3", on: false);
        draft.Pick("2", on: true);
        draft.Edit(draft.Employees[1], on: true);
        draft.Edit(draft.Employees[1], on: false);
        service.Says(Path, """[{"id":"a"},{"id":"b"}]""");
        await root.CreateProposed(draft);
        Assert.Equal(Json.Parse("""{"proposal":7,"picks":["1","2"],"edits":{"1":{"name":"掌柜","duty":"统筹","group":"电商","lead":true,"prompt":"你负责。"} },"agent":"claude"}"""), service.Sent[^1].Body);
        Assert.Null(root.Sheet);
        Assert.StartsWith("已保存 2 位数字员工", root.Toast, StringComparison.Ordinal);
    });

    [Fact]
    public void Closed_before_create_it_comes_back_as_it_was_left() => With(async (root, service) =>
    {
        (await Opened(root, edit: "1")).Put("1", "name", "掌柜");
        root.CloseSheet();
        Assert.Equal("掌柜", (await Opened(root)).Edits["1"]["name"].Str);
        // Refused, the sheet stays with what was written.
        service.Says(Path, """{"message":"名字太长"}""", HttpStatusCode.BadRequest);
        await root.CreateProposed(Assert.IsType<ProposalSheet>(root.Sheet).Draft);
        Assert.Equal(("名字太长", "掌柜"), (root.Problems[0].Problem.Title, Assert.IsType<ProposalSheet>(root.Sheet).Draft.Edits["1"]["name"].Str));
        root.CloseSheet();
        service.Says($"{Path}/decline", "{}");
        await root.DeclineProposal("c1", 7);
        service.Says(Path, Four);
        Assert.False((await Opened(root)).Editing("1"));
    });

    /// <summary>The service says a little else of the same proposal: a name was taken, someone it changes was deleted.</summary>
    [Fact]
    public void What_was_changed_stays_when_the_same_proposal_reads_differently() => With(async (root, service) =>
    {
        var draft = await Opened(root, edit: "1");
        draft.Put("1", "name", "掌柜");
        draft.Agent = "codex";
        root.CloseSheet();
        service.Says(Path, Four.Replace("""{"prompt":"旧。"}""", "null", StringComparison.Ordinal).Replace("""写。","existing":true""", """写。","existing":false""", StringComparison.Ordinal));
        var again = await Opened(root);
        Assert.Equal(("掌柜", "codex"), (again.Edits["1"]["name"].Str, again.Agent));
        // The one deleted since cannot be saved, and is drawn so.
        Assert.Equal(["1"], again.Picks);
        Assert.True(ProposalDraft.Gone(again.Employees[2]) && !again.Employees[1]["existing"].Truthy);
        // Another proposal starts anew.
        service.Says(Path, Four.Replace("\"proposal\":7", "\"proposal\":8", StringComparison.Ordinal));
        await root.OpenProposal("c1", 8);
        Assert.False(Assert.IsType<ProposalSheet>(root.Sheet).Draft.Editing("1"));
    });

    [Fact]
    public void One_acted_on_already_or_not_read_does_not_open() => With(async (root, service) =>
    {
        await root.OpenProposal("c1", 6);
        Assert.Equal((null, "这一批数字员工已经处理过，或者被新的一批替换了"), (root.Sheet, root.Toast));
        service.Says(Path, "null");
        await root.OpenProposal("c1", 7);
        Assert.Null(root.Sheet);
        service.Says(Path, """{"message":"坏了"}""", HttpStatusCode.InternalServerError);
        await root.OpenProposal("c1", 7);
        Assert.Equal((null, "打不开这一批数字员工"), (root.Sheet, root.Problems[0].Problem.Context));
        service.Says(Path, Four);
        var asked = root.OpenProposal("c1", 7);
        root.Open(new Screen.Inbox());
        await asked;
        Assert.Null(root.Sheet);
    });
}
