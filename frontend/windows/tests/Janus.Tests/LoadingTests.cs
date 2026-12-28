using System.Net;
using Janus.Base;
using Janus.State;

namespace Janus.Tests;

/// <summary>What a page reads and changes: said on the page while there is nothing yet, over it once there is.</summary>
public sealed class LoadingTests
{
    private sealed class Page
    {
        public Loadable<Json> Shown { get; private set; } = new Loadable<Json>.Idle();
        public List<string> Went { get; } = [];
        public Task Read(AppStore store) => store.Load("thing", "/api/thing", "读取失败", () => Shown, v => { Shown = v; Went.Add(v.GetType().Name); }, j => j);
    }

    [Fact]
    public void The_first_failure_is_the_pages_and_a_later_one_leaves_what_was_read() => OneThread.Run(async () =>
    {
        var service = new FakeService();
        var store = service.Store();
        var page = new Page();
        Assert.False(page.Shown.Asked);
        service.Says("/api/thing", """{"message":"坏了","error":{"title":"坏了"}}""", HttpStatusCode.InternalServerError);
        await page.Read(store);
        Assert.Equal(["Loading", "Failed"], page.Went);
        Assert.Equal(("坏了", "读取失败"), (page.Shown.Problem!.Title, page.Shown.Problem.Context));
        Assert.Empty(store.Problems);

        service.Says("/api/thing", """{"n":1}""");
        await page.Read(store);
        Assert.Equal(1, page.Shown.Value!["n"].Int);
        service.Says("/api/thing", """{"error":{"title":"又坏了"}}""", HttpStatusCode.InternalServerError);
        await page.Read(store);
        Assert.Equal(1, page.Shown.Value!["n"].Int);
        var raised = Assert.Single(store.Problems);
        service.Says("/api/thing", """{"n":2}""");
        await raised.Retry!();
        Assert.Equal(2, page.Shown.Value!["n"].Int);
        Assert.Empty(store.Problems);
    });

    [Fact]
    public void A_change_reads_again_whether_it_was_taken_or_refused() => OneThread.Run(async () =>
    {
        var service = new FakeService();
        var store = service.Store();
        var read = 0;
        Task Again() { read++; return Task.CompletedTask; }
        service.Says("/api/do", """{"ok":true}""");
        Assert.Equal(true, (await store.Mutate(a => a.Post("/api/do", Json.Of()), then: Again))?["ok"].Bool);
        service.Says("/api/do", """{"error":{"title":"还在用"}}""", HttpStatusCode.Conflict);
        Assert.Null(await store.Mutate(a => a.Post("/api/do", Json.Of()), "没有删掉", Again));
        Assert.Equal(2, read);
        Assert.Equal(("还在用", "没有删掉"), (store.Problems[0].Problem.Title, store.Problems[0].Problem.Context));
    });
}
