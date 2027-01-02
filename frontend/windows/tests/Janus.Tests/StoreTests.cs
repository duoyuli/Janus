using System.Net;
using Janus.Base;
using Janus.State;
using static Janus.Tests.OneThread;

namespace Janus.Tests;

public sealed class StoreTests
{
    private const string OneProject = """{"projects":[{"id":"p1","name":"画图","path":"C:\\画图"}],"employees":[],"agents":[],"presets":[]}""";

    [Fact]
    public void It_reads_everything_opens_the_first_page_and_follows_the_stream() => Run(async () =>
    {
        var service = new FakeService();
        var store = service.Store();
        await store.Boot();
        Assert.Equal(new Screen.Start(StartPlace.Anywhere), store.Screen);
        await Until(() => service.Streams.Count == 1, "the stream");
        await service.Streams[0].Say("ready", "{}");
        await Until(() => service.Count("GET /api/setup") == 2, "the read once it is open");
        Assert.Equal("zh", service.Sent.Single(s => s.Path == "/api/language").Body["language"].Str);
        // Another client made a project.
        service.Says("/api/setup", OneProject);
        await service.Streams[0].Say("projects", "{}");
        await Until(() => store.Project("p1") is not null, "the project");
        // 项目主控 is on another Agent: whether Loops work is on their row in the sidebar.
        var read = service.Count("GET /api/sidebar");
        await service.Streams[0].Say("employees", "{}");
        await Until(() => service.Count("GET /api/sidebar") > read, "the sidebar");
        store.Close();
    });

    /// <summary>The server writes in the app's language: what is kept of it is read again in the new one.</summary>
    [Fact]
    public void Another_language_reads_again_the_time_zone_and_the_kinds_of_Agent() => Run(async () =>
    {
        var service = new FakeService();
        var store = service.Store();
        store.Listen(new PreferencesStore(store));
        await store.Boot();
        var (meta, zone) = (service.Count("GET /api/meta"), service.Count("GET /api/time-zone"));
        await store.LanguageChanged();
        Assert.True(service.Count("GET /api/meta") > meta && service.Count("GET /api/time-zone") > zone);
        store.Close();
    });

    [Fact]
    public void A_change_that_reached_nobody_is_over_before_the_page_is_read_again() => Run(async () =>
    {
        var service = new FakeService();
        var store = service.Store();
        var reading = new TaskCompletionSource();
        service.Gone = true;
        Assert.Null(await store.Mutate(a => a.Delete("/api/setup/presets/p"), then: () => reading.Task).WaitAsync(TimeSpan.FromSeconds(5)));
        Assert.Single(store.Problems);
        // One the server refused is over once the page shows how it is there.
        service.Gone = false;
        var refused = store.Mutate(a => a.Delete("/api/setup/presets/p"), then: () => reading.Task);
        await Until(() => store.Problems.Count == 2, "the refusal");
        Assert.False(refused.IsCompleted);
        reading.SetResult();
        Assert.Null(await refused);
        // Done after all, that nobody was reached is past; what was refused stays said.
        service.Says("/api/setup/presets/p", "{}");
        Assert.NotNull(await store.Mutate(a => a.Delete("/api/setup/presets/p")));
        Assert.Equal("没有", Assert.Single(store.Problems).Problem.Title);
    });

    /// <summary>One store reading slowly held up every notice behind it, for the others too.</summary>
    [Fact]
    public void A_store_that_reads_slowly_holds_up_no_notice() => Run(async () =>
    {
        var service = new FakeService();
        var store = service.Store();
        Slow slow = new(), other = new();
        other.Go.SetResult();
        store.Listen(slow, other);
        await store.Boot();
        await Until(() => service.Streams.Count == 1, "the stream");
        await service.Streams[0].Say("ready", "{}");
        for (var n = 0; n < 20; n++) await service.Streams[0].Say("agents", $$"""{"agent":"a{{n}}"}""");
        await Until(() => other.Heard.Sum() == 20, "the other store hears them all");
        Assert.Equal([1], slow.Heard);
        slow.Go.SetResult();
        await Until(() => slow.Heard.Sum() == 20, "the slow one hears the rest");
        Assert.Equal([1, 19], slow.Heard);
        store.Close();
    });

    private sealed class Slow : IStreamListener
    {
        public TaskCompletionSource Go { get; } = new();
        public List<int> Heard { get; } = [];

        Task IStreamListener.Heard(IReadOnlyList<Janus.Wire.StreamNotice> notices)
        {
            Heard.Add(notices.Count);
            return Go.Task;
        }
    }

    [Fact]
    public void Many_notices_at_once_are_read_once() => Run(async () =>
    {
        var service = new FakeService();
        var store = service.Store();
        await store.Boot();
        await Until(() => service.Streams.Count == 1, "the stream");
        var before = service.Count("GET /api/sidebar");
        for (var i = 0; i < 20; i++) await service.Streams[0].Say("run", $$"""{"run":"r{{i}}"}""");
        await Until(() => service.Count("GET /api/sidebar") > before, "the read");
        await Task.Delay(100);
        Assert.InRange(service.Count("GET /api/sidebar") - before, 1, 3);
        store.Close();
    });

    [Fact]
    public void A_stream_that_ends_is_opened_again_and_everything_read() => Run(async () =>
    {
        var service = new FakeService();
        var store = service.Store();
        await store.Boot();
        await Until(() => service.Streams.Count == 1, "the stream");
        await service.Streams[0].Say("ready", "{}");
        await Until(() => service.Count("GET /api/setup") == 2, "the first read");
        service.Gone = true;
        service.Streams[0].End();
        await Until(() => store.ServiceLostAt is not null, "the loss");
        // A read that meets it says nothing of its own: the page says it once.
        await store.LoadSetup();
        Assert.Empty(store.Problems);
        service.Says("/api/setup", OneProject);
        service.Gone = false;
        await Until(() => service.Streams.Count == 2, "the second stream");
        await service.Streams[1].Say("ready", "{}");
        await Until(() => store.Project("p1") is not null, "what changed meanwhile");
        Assert.Null(store.ServiceLostAt);
        store.Close();
        service.Streams[1].End();
        await Task.Delay(100);
        Assert.Equal(2, service.Streams.Count);
    });

    [Fact]
    public void A_failed_read_shows_until_it_works_and_closed_stays_away() => Run(async () =>
    {
        var service = new FakeService();
        var store = service.Store();
        service.Says("/api/setup", """{"error":{"title":"坏了","fix":""},"message":"坏了"}""", HttpStatusCode.InternalServerError);
        await store.LoadSetup();
        await store.LoadSetup();
        var shown = Assert.Single(store.Problems);
        Assert.Equal(("坏了", "读取设置失败"), (shown.Problem.Title, shown.Problem.Context));
        store.Dismiss(shown);
        await store.LoadSetup();
        Assert.Empty(store.Problems);
        service.Says("/api/setup", OneProject);
        await store.LoadSetup();
        service.Says("/api/setup", """{"error":{"title":"坏了","fix":""},"message":"坏了"}""", HttpStatusCode.InternalServerError);
        await store.LoadSetup();
        Assert.Single(store.Problems);
        service.Says("/api/setup", OneProject);
        await store.Problems[0].Retry!();
        Assert.Empty(store.Problems);
    });

    [Fact]
    public void A_part_that_cannot_be_drawn_is_told_once_until_it_is_drawn()
    {
        var store = new FakeService().Store();
        Assert.True(store.CouldNotDraw("Pane", new InvalidOperationException("一")));
        // Drawn again with every change of a reply.
        Assert.False(store.CouldNotDraw("Pane", new InvalidOperationException("二")));
        var shown = Assert.Single(store.Problems);
        Assert.Contains("一", shown.Problem.Detail, StringComparison.Ordinal);
        Assert.Equal(Problem.Party.Janus, shown.Problem.Owner);
        store.Dismiss(shown);
        Assert.False(store.CouldNotDraw("Pane", new InvalidOperationException("三")));
        Assert.Empty(store.Problems);
        store.CouldNotDraw("Other", new InvalidOperationException("四"));
        store.Drew("Pane");
        Assert.Single(store.Problems);
        Assert.True(store.CouldNotDraw("Pane", new InvalidOperationException("五")));
        Assert.Equal(2, store.Problems.Count);
        store.Drew("Pane");
        store.Drew("Other");
        Assert.Empty(store.Problems);
    }

    [Fact]
    public void An_answer_that_says_the_same_changes_nothing() => Run(async () =>
    {
        var service = new FakeService();
        service.Says("/api/setup", OneProject);
        var store = service.Store();
        await store.LoadSetup();
        var changes = 0;
        store.Changed += _ => changes++;
        await store.LoadSetup();
        Assert.Equal(0, changes);
    });

    [Fact]
    public void Back_and_forward_walk_the_pages_and_a_page_that_is_gone_leaves_both_ways()
    {
        var store = new FakeService().Store();
        Screen a = new Screen.Project("a"), b = new Screen.Record("b", Owner.Solo), c = new Screen.Inbox();
        store.Open(a);
        store.Open(b);
        store.Open(b);
        store.Open(c);
        Assert.Equal([a, b], store.BackStack);
        store.GoBack();
        Assert.Equal((b, 1), (store.Screen, store.ForwardStack.Count));
        store.OpenSettings();
        store.GoBack();
        Assert.Equal((b, false), (store.Screen, store.ShowingSettings));
        store.Leave(b);
        Assert.Equal(a, store.Screen);
        store.GoForward();
        Assert.Equal(c, store.Screen);
        store.Leave(a);
        Assert.False(store.CanGoBack);
        store.Leave(c);
        Assert.Equal(new Screen.Start(StartPlace.Anywhere), store.Screen);
        for (var i = 0; i < 200; i++) store.Open(new Screen.Project($"{i}"));
        Assert.Equal(AppStore.HistoryLimit, store.BackStack.Count);
    }

    [Fact]
    public void How_the_sidebar_is_kept_comes_back()
    {
        var defaults = new Defaults();
        var side = new SidebarModel(defaults, new FakeService().Api);
        Assert.True(side.Open);
        side.Open = false;
        side.Fold("p1");
        side.Grouping = SidebarModel.By.State;
        var again = new SidebarModel(defaults, new FakeService().Api);
        Assert.Equal((false, SidebarModel.By.State), (again.Open, again.Grouping));
        Assert.Equal(["p1"], again.Folded);
        again.Fold("p1");
        Assert.Empty(new SidebarModel(defaults, new FakeService().Api).Folded);
    }
}
