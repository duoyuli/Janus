using Janus.State;
using Janus.Wire;
using static Janus.Tests.OneThread;

namespace Janus.Tests;

/// <summary>What stands beside a project's records: who watches it, what is remembered of it.</summary>
public sealed class ProjectAsideTests
{
    [Fact]
    public void Loops_are_read_with_everything_and_again_when_one_or_what_it_dispatched_changed() => Run(async () =>
    {
        var service = new FakeService();
        service.Says("/api/loops", """
            {"loops":[{"id":"l1","project":"site","title":"看报错","byPerson":{"id":"zhou","name":"小周"},"scheduleText":"每小时","wakes":"今天 05:00 开工"},
                      {"id":"l2","project":"ledger","scheduleText":"每天","pill":{"text":"已暂停"}}]}
            """);
        var loops = new LoopsStore(service.Store());
        await loops.ReadAll();
        Assert.Equal(("看报错", "小周", "每小时，今天 05:00 开工"), loops.Of("site").Select(l => (l.Title, l.Person.Name, l.When)).Single());
        Assert.Equal("每天，已暂停", loops.Of("ledger").Single().When);
        await loops.Heard(new StreamNotice.Run("r1"));
        Assert.Equal(1, service.Count("GET /api/loops"));
        await loops.Heard(new StreamNotice.Run("r1", "l1"));
        await loops.Heard(new StreamNotice.Thing(StreamNotice.Things.Loop));
        Assert.Equal(3, service.Count("GET /api/loops"));
    });

    [Fact]
    public void Only_a_memory_that_has_shown_is_read_again() => Run(async () =>
    {
        var service = new FakeService();
        service.Says("/api/projects/site/memories", """{"memories":[{"id":"m1","title":"用 pnpm","kindLabel":"约定"}]}""");
        service.Says("/api/setup", """{"projects":[{"id":"site","name":"网站"}]}""");
        var store = service.Store();
        await store.ReadAll();
        var memory = new MemoryStore(store);
        await memory.Heard(new StreamNotice.Memory("site"));
        await memory.ReadAll();
        Assert.Equal(0, service.Count("GET /api/projects/site/memories"));
        await memory.Load("site");
        Assert.Equal(("用 pnpm", "约定"), memory.Of("site")!.All.Select(m => (m.Title, m.Kind)).Single());
        await memory.Heard(new StreamNotice.Memory("site"));
        await memory.Heard(new StreamNotice.Memory("ledger"));
        Assert.Equal(2, service.Count("GET /api/projects/site/memories"));
    });
}
