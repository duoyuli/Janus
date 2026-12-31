using System.Net;
using Janus.Base;
using Janus.State;
using Janus.Wire;
using static Janus.Tests.OneThread;

namespace Janus.Tests;

public sealed class MemoryTests
{
    private const string Three = """
        {"kinds":[{"id":"howto","label":"做法"},{"id":"pitfall","label":"坑"}],
         "memories":[{"id":"m1","project":"site","kind":"howto","kindLabel":"做法","title":"怎么跑测试","hook":"先装依赖","body":"Run just test","source":"小周","basisLabel":"核对过","usage":"查到 2 次","origin":"",
                      "refs":[{"path":"a.md"},{"path":"b.md"}],"recordId":"r1","recordOwner":"run","recordTitle":"整理","sharedContextLine":"- 先装依赖"},
                     {"id":"m2","project":"site","kind":"pitfall","kindLabel":"坑","title":"端口","hook":"别用 7878","body":"占用","attentionLabel":"依据的文件没了"}],
         "takenOut":[{"id":"m3","project":"site","title":"旧的","takenOut":"整理时删掉","keptUntil":"留到 1月1日"}],
         "consolidation":{"running":null,"canStart":true,"repository":true,"last":{"solo":"s1","label":"改写 1 条","at":5}}}
        """;

    private static ProjectMemory Read(string json = Three) => new(Json.Parse(json));
    private static string[] Listed(MemoryFilter filter) => [.. filter.Listed(Read()).Select(m => m.Id)];

    [Fact]
    public void A_memory_says_what_the_server_says_beside_it()
    {
        var (first, second) = (Read().All[0], Read().All[1]);
        Assert.Equal(["核对过", "查到 2 次"], first.Facts);
        Assert.Equal(("r1", Owner.Run, "整理"), first.Record);
        Assert.Equal(["a.md", "b.md"], first.Files);
        Assert.Null(first.Attention);
        Assert.Equal(("依据的文件没了", true), (second.Attention, second.Record is null));
        Assert.Equal(("整理时删掉", "留到 1月1日"), Read().TakenOut.Single().TakenOut);
        Assert.Equal(("s1", "改写 1 条", 5.0), Read().Last);
    }

    [Fact]
    public void The_page_lists_a_part_with_every_word_typed()
    {
        Assert.Equal(["m1", "m2"], Listed(MemoryFilter.Everything));
        Assert.Equal(["m2"], Listed(new(MemoryFilter.Part.ToCheck)));
        Assert.Equal(["m1"], Listed(new(new("howto"))));
        Assert.Equal(["m1"], Listed(new(MemoryFilter.Part.All, " JUST  依赖 ")));
        Assert.Empty(Listed(new(new("pitfall"), "依赖")));
        Assert.Equal(["全部 2", "做法", "坑", "需要核对 1"], MemoryFilter.Everything.Parts(Read()).Select(p => p.Title));
        // The part for ones to check goes with the last of them, unless it is the one shown.
        var fine = Read("""{"memories":[{"id":"m1"}]}""");
        Assert.Equal(["全部 1"], MemoryFilter.Everything.Parts(fine).Select(p => p.Title));
        Assert.Equal(["全部 1", "需要核对 0"], new MemoryFilter(MemoryFilter.Part.ToCheck).Parts(fine).Select(p => p.Title));
    }

    [Fact]
    public void One_is_saved_only_with_a_title_a_line_and_a_body()
    {
        var draft = MemoryDraft.Of(Read().All[0]);
        Assert.Null(draft.Missing);
        Assert.Equal("标题、摘要和正文都要写", (draft with { Hook = " \n" }).Missing);
    }

    [Fact]
    public void Deleting_asks_first_and_a_refusal_shows() => Run(async () =>
    {
        var service = new FakeService();
        service.Says("/api/projects/site/memories", Three);
        var store = service.Store();
        var memory = new MemoryStore(store);
        await memory.Load("site");
        var first = memory.Of("site")!.All[0];
        service.Effects.Yes = false;
        Assert.False(await memory.Delete(first));
        Assert.Equal(0, service.Count("DELETE /api/memories/m1"));
        service.Effects.Yes = true;
        service.Says("/api/memories/m1", """{"message":"不行"}""", HttpStatusCode.Conflict);
        Assert.False(await memory.Delete(first));
        Assert.Single(store.Problems);
        service.Says("/api/memories/m1", "{}");
        Assert.True(await memory.Delete(first));
        Assert.Equal(3, service.Count("GET /api/projects/site/memories"));
    });

    [Fact]
    public void Added_to_the_shared_context_as_it_was_just_saved() => Run(async () =>
    {
        var service = new FakeService();
        service.Says("/api/setup", """{"agents":[],"employees":[],"projects":[{"id":"site","name":"网站","sharedContext":"旧的"}],"presets":[]}""");
        service.Says("/api/projects/site/memories", Three);
        service.Says("/api/memories/m1", "{}");
        service.Says("/api/projects/site/shared-context/draft", """{"text":"旧的\n- 新的"}""");
        var store = service.Store();
        var memory = new MemoryStore(store);
        await memory.Load("site");
        var first = memory.Of("site")!.All[0];
        service.Says("/api/projects/site/memories", Three.Replace("- 先装依赖", "- 新的", StringComparison.Ordinal));
        await memory.AddToSharedContext(first, MemoryDraft.Of(first) with { Hook = "新的" });
        Assert.Equal("- 新的", service.Sent.Single(s => s.Path.EndsWith("/draft", StringComparison.Ordinal)).Body["lines"].Array[0].Str);
        Assert.Equal(new SharedContextSheet("site", "旧的\n- 新的"), store.Sheet);
        // One the server did not save is not added.
        store.CloseSheet();
        service.Says("/api/memories/m1", """{"message":"不行"}""", HttpStatusCode.Conflict);
        await memory.AddToSharedContext(first, MemoryDraft.Of(first) with { Hook = "再改" });
        Assert.Null(store.Sheet);
    });

    [Fact]
    public void A_consolidation_shows_what_it_changed_and_is_undone_once_agreed() => Run(async () =>
    {
        var service = new FakeService();
        service.Says("/api/solos/s1", """{"run":{"snapshot":{"project":{"id":"site"}}}}""");
        service.Says("/api/memories/consolidations/s1", """{"canUndo":true,"changes":[{"did":"改写","title":"怎么跑测试","reason":"合并","state":"","before":{"title":"旧","body":"b"},"after":null}]}""");
        service.Says("/api/memories/consolidations/s1/undo", """{"text":"撤销了"}""");
        var store = service.Store();
        var memory = new MemoryStore(store);
        await memory.LoadConsolidation("s1");
        Assert.Equal("site", memory.ProjectOf("s1"));
        var change = memory.Changes("s1")!.All.Single();
        Assert.Equal(("合并", ("旧", "b"), true), (change.Why, change.Before, change.After is null));
        // Another client's change to the memory is read, too, while the consolidation is on screen: elsewhere it may be deleted by now.
        await memory.Heard([new StreamNotice.Memory("site")]);
        await memory.Heard([new StreamNotice.Run("s1")]);
        await memory.ReadAll();
        Assert.Equal(1, service.Count("GET /api/memories/consolidations/s1"));
        store.Open(new Screen.Record("s1", Owner.Solo));
        await memory.Heard([new StreamNotice.Memory("site")]);
        await memory.ReadAll();
        Assert.Equal(3, service.Count("GET /api/memories/consolidations/s1"));
        service.Effects.Yes = false;
        await memory.Undo("s1");
        Assert.Equal(0, service.Count("POST /api/memories/consolidations/s1/undo"));
        service.Effects.Yes = true;
        await memory.Undo("s1");
        Assert.Equal("撤销了", store.Toast);
    });

    [Fact]
    public void A_deleted_projects_memory_is_not_read_again() => Run(async () =>
    {
        var service = new FakeService();
        service.Says("/api/setup", """{"agents":[],"employees":[],"projects":[{"id":"site","name":"网站"}],"presets":[]}""");
        service.Says("/api/projects/site/memories", Three);
        var store = service.Store();
        var memory = new MemoryStore(store);
        await store.ReadAll();
        await memory.Load("site");
        await memory.ReadAll();
        await memory.Heard([new StreamNotice.Memory("site")]);
        Assert.Equal(3, service.Count("GET /api/projects/site/memories"));
        service.Says("/api/setup", """{"agents":[],"employees":[],"projects":[],"presets":[]}""");
        await store.ReadAll();
        await memory.ReadAll();
        await memory.Heard([new StreamNotice.Memory("site")]);
        Assert.Equal(3, service.Count("GET /api/projects/site/memories"));
    });

    [Fact]
    public void Only_a_consolidation_has_an_outcome()
    {
        static ConsolidationOutcome? Of(string view) => new RecordView(Json.Parse(view)).Consolidation;
        Assert.Equal(new("整理项目记忆", "改写 1 条", null, null), Of("""{"run":{"kind":"consolidation"},"page":{"title":"整理项目记忆"},"consolidated":{"text":"改写 1 条"}}"""));
        Assert.Equal("没有做完", Of("""{"run":{"kind":"consolidation"},"page":{"title":"整理项目记忆","unfinished":"没有做完"}}""")?.Unfinished);
        Assert.Null(Of("""{"run":{"kind":"chat"},"page":{"title":"聊聊"}}"""));
    }
}
