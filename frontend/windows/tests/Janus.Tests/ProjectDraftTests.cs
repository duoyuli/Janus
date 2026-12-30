using Janus.Base;
using Janus.State;
using Janus.Wire;
using static Janus.Tests.OneThread;

namespace Janus.Tests;

public sealed class ProjectDraftTests
{
    private static async Task<(FakeService, AppStore, ProjectDraft)> Opened(string context = "")
    {
        var service = new FakeService();
        service.Says("/api/setup", $$"""{"limits":{"sharedContext":5},"projects":[{"id":"w1","name":"账本","path":"C:\\ledger","who":{"agent":"codex"},"sharedContext":"{{context}}","aboutYou":true}]}""");
        service.Says("/api/setup/projects", """{"id":"w1"}""");
        var store = service.Store();
        await store.LoadSetup();
        return (service, store, new(store, store.Project("w1")!));
    }

    [Fact]
    public void Only_what_was_changed_makes_it_unsaved_and_goes_to_the_server() => Run(async () =>
    {
        var (service, _, draft) = await Opened();
        Assert.Equal((false, (string?)null), (draft.Dirty, draft.Blocked));
        draft.Name = "新账本";
        draft.Keeper = new Who.Single(new(One.Kind.Agent, "claude"));
        draft.ReadCommits = true;
        draft.Who = new(One.Kind.Agent, "pi");
        Assert.True(draft.Dirty);
        Assert.True(await draft.Save());
        var body = Assert.Single(service.Sent).Body;
        Assert.Equal(("新账本", @"C:\ledger", "pi", "claude", true, true),
            (body["name"].Str, body["path"].Str, body["who"]["agent"].Str, body["keeper"]["agent"].Str, body["readCommits"].Truthy, body["aboutYou"].Truthy));
        draft.Name = "账本";
        draft.Keeper = null;
        draft.Who = new(One.Kind.Agent, "codex");
        draft.ReadCommits = false;
        Assert.False(draft.Dirty);
    });

    [Fact]
    public void It_says_why_it_cannot_be_saved() => Run(async () =>
    {
        var (_, _, draft) = await Opened();
        draft.Name = " ";
        Assert.Equal("先起个名字", draft.Blocked);
        draft.Name = "账本";
        draft.Folder = new(Exists: false, Git: false, null, "");
        Assert.Equal("这个文件夹不存在", draft.Blocked);
        draft.Folder = null;
        draft.SharedContext = "一二三四五六";
        Assert.Equal((true, "共享资料最多 5 字"), (draft.TooLong, draft.Blocked));
    });

    [Fact]
    public void A_shared_context_that_was_too_long_already_may_stay() => Run(async () =>
    {
        var (_, _, draft) = await Opened("一二三四五六七");
        draft.SharedContext = "一二三四五六";
        Assert.Equal((true, (string?)null), (draft.TooLong, draft.Blocked));
    });

    [Fact]
    public void The_shared_context_opens_as_the_server_has_it_now() => Run(async () =>
    {
        var (service, store, _) = await Opened("旧");
        service.Says("/api/setup", """{"projects":[{"id":"w1","sharedContext":"别处改的"}]}""");
        await store.EditSharedContext("w1");
        Assert.Equal(new SharedContextSheet("w1", "别处改的"), store.Sheet);
        await store.EditSharedContext("gone");
        Assert.Equal("shared-context:w1", store.Sheet!.Id);
    });
}
