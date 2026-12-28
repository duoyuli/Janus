using System.Net;
using Janus.Base;
using Janus.State;
using Janus.Wire;
using static Janus.Tests.OneThread;

namespace Janus.Tests;

public sealed class ProjectTests
{
    private const string None = """{"projects":[]}""";
    private const string One = """
        {"projects":[{"id":"p1","name":"账本","path":"C:\\账本","who":{"employee":"zhou"},"whoName":"小周","sharedContext":"一行一笔","aboutYou":true,"readCommits":false,"keeper":{"agent":"codex"}}],"limits":{"sharedContext":5}}
        """;
    private const string Sidebar = """{"projects":[{"id":"p1","name":"账本","records":[{"id":"c1","owner":"solo","title":"记一笔","project":"p1","projectName":"账本"}]}]}""";

    private static (FakeService, AppStore, NoEffects) Made()
    {
        var service = new FakeService();
        service.Says("/api/setup", One);
        service.Says("/api/sidebar", Sidebar);
        service.Says("/api/setup/projects", "{}");
        return (service, service.Store(), service.Effects);
    }

    [Fact]
    public void One_field_changed_leaves_the_rest_as_it_was() => Run(async () =>
    {
        var (service, store, _) = Made();
        await store.LoadSetup();
        Assert.True(await store.ChangeProject("p1", "sharedContext", "新的"));
        Assert.Equal(Json.Parse("""{"id":"p1","name":"账本","path":"C:\\账本","who":{"employee":"zhou"},"sharedContext":"新的","aboutYou":true,"readCommits":false,"keeper":{"agent":"codex"}}"""),
            service.Sent.Single().Body);
        Assert.False(await store.ChangeProject("gone", "name", "x"));
        Assert.Equal("这个项目已经不在了", Assert.Single(store.Problems).Problem.Title);
    });

    [Fact]
    public void Deleting_asks_with_the_servers_words_and_leaves_every_page_of_it() => Run(async () =>
    {
        var (service, store, effects) = Made();
        service.Says("/api/setup/projects/p1/deletion", """{"title":"删除项目「账本」？","text":"会删除 1 个对话。","warnings":["1 件事还在进行"]}""");
        await store.LoadSetup();
        await store.LoadSidebar();
        store.Open(new Screen.Inbox());
        store.Open(new Screen.Record("c1", Owner.Solo));
        store.Open(new Screen.Loops("p1"));
        store.Open(new Screen.Project("p1"));
        Assert.False(await store.Delete(store.Project("p1")!));
        Assert.Equal(("删除项目「账本」？", "1 件事还在进行"), (effects.Asked!.Title, effects.Asked.Warnings.Single()));
        Assert.Equal(0, service.Count("DELETE /api/setup/projects/p1"));

        effects.Yes = true;
        service.Answers["/api/setup/projects/p1"] = _ =>
        {
            service.Says("/api/setup", None);
            service.Says("/api/sidebar", "{}");
            return (HttpStatusCode.OK, "{}");
        };
        Assert.True(await store.Delete(store.Project("p1")!));
        Assert.Equal(new Screen.Inbox(), store.Screen);
        Assert.False(store.CanGoBack || store.CanGoForward);
        Assert.Equal("已删除项目「账本」", store.Toast);
    });

    [Fact]
    public void A_deletion_that_fails_keeps_the_project_and_its_pages() => Run(async () =>
    {
        var (service, store, effects) = Made();
        effects.Yes = true;
        service.Says("/api/setup/projects/p1/deletion", """{"title":"删除？","text":""}""");
        service.Says("/api/setup/projects/p1", """{"message":"删不掉"}""", HttpStatusCode.InternalServerError);
        await store.LoadSetup();
        store.Open(new Screen.Project("p1"));
        Assert.False(await store.Delete(store.Project("p1")!));
        Assert.Equal(("删不掉", "删除失败"), (store.Problems[0].Problem.Title, store.Problems[0].Problem.Context));
        Assert.Equal(new Screen.Project("p1"), store.Screen);
    });

    [Fact]
    public void Shared_context_over_its_limit_may_only_get_shorter() => Run(async () =>
    {
        var (_, store, _) = Made();
        await store.LoadSetup();
        var project = store.Project("p1");
        (bool, bool) Length(string text, Project? of) => store.SharedContextLength(text, of) is var n ? (n.Long, n.Savable) : default;
        Assert.Equal((false, true), Length("一二三四五", project));
        // Counted by character, not by UTF-16 unit, without the space around it.
        Assert.Equal((false, true), Length(" 😀😀😀😀😀\n", project));
        Assert.Equal((true, false), Length("一二三四五六", project));
        var over = new Project(Json.Of(("sharedContext", "一二三四五六七")));
        Assert.Equal((true, true), Length("一二三四五六", over));
        Assert.Equal((true, false), Length("一二三四五六七八", over));
    });

    [Fact]
    public void A_record_is_deleted_once_the_person_agrees_and_a_task_can_stop_asking() => Run(async () =>
    {
        var (service, store, effects) = Made();
        RecordRow task = new(Json.Parse("""{"id":"r1","owner":"run","title":"发布"}""")), busy = new(Json.Parse("""{"id":"r2","delete":{"ok":false,"why":"还在做，先停下"}}"""));
        service.Says("/api/runs/r1", """{"note":"补丁在这里"}""");
        await store.Delete(busy);
        Assert.Equal(("还在做，先停下", null), (store.Toast, effects.Asked));
        await store.Delete(task);
        Assert.Equal(0, service.Count("DELETE /api/runs/r1"));
        effects.Yes = true;
        store.Open(new Screen.Inbox());
        store.Open(new Screen.Record("r1", Owner.Run));
        await store.Delete(task);
        Assert.Equal((new Screen.Inbox(), "补丁在这里"), (store.Screen, store.Toast));
        effects.Asked!.NeverAgain!();
        effects.Yes = false;
        await store.Delete(task);
        Assert.Equal(2, service.Count("DELETE /api/runs/r1"));
        // A chat is asked for each time.
        await store.Delete(new RecordRow(Json.Parse("""{"id":"c1","owner":"solo","title":"聊"}""")));
        Assert.Equal("删除对话？", effects.Asked.Title);
        Assert.Equal(0, service.Count("DELETE /api/solos/c1"));
    });

    [Fact]
    public void A_title_the_server_refuses_says_why() => Run(async () =>
    {
        var (service, store, _) = Made();
        service.Says("/api/solos/c1/actions", """{"message":"标题不能为空"}""", HttpStatusCode.BadRequest);
        store.Renaming = ("c1", AppStore.ListPlace.Page);
        await store.Rename("c1", Owner.Solo, "");
        Assert.Null(store.Renaming);
        Assert.Equal("改名失败", store.Problems[0].Problem.Context);
        Assert.Equal(Json.Of(("type", "rename"), ("title", "")), service.Sent[0].Body);
    });
}
