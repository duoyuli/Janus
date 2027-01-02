using Janus.Base;
using Janus.State;
using static Janus.Tests.OneThread;

namespace Janus.Tests;

/// <summary>The guide for a new Janus: when it opens by itself, and that it does so once.</summary>
public sealed class GuideTests
{
    private static string Sidebar(params bool[] done) =>
        Json.Of(("getStarted", Json.Of(("steps", Json.List(done.Select(d => Json.Of(("done", d)))))))).ToString();

    private static async Task<AppStore> Booted(FakeService service, Defaults defaults)
    {
        var store = service.Store(defaults);
        await store.Boot();
        return store;
    }

    [Fact]
    public void It_opens_by_itself_until_the_person_closes_it() => Run(async () =>
    {
        var (service, defaults) = (new FakeService(), new Defaults());
        service.Says("/api/setup", """{"agents":[],"byAgent":{"prompt":"帮我配置 Janus。"}}""");
        service.Says("/api/sidebar", Sidebar(true, false));
        var store = await Booted(service, defaults);
        Assert.IsType<GuideSheet>(store.Sheet);
        // Left open when the app ended: it was not seen to its end.
        store.Close();
        store = await Booted(service, defaults);
        Assert.IsType<GuideSheet>(store.Sheet);
        store.CloseSheet();
        store.Close();
        store = await Booted(service, defaults);
        Assert.Null(store.Sheet);
        store.OpenSettings(SettingsTab.General);
        store.ReplayGuide();
        Assert.True(store is { Sheet: GuideSheet, ShowingSettings: false });
        store.CopySetupLine();
        Assert.Equal("帮我配置 Janus。", service.Effects.Copied);
        store.Close();
    });

    [Fact]
    public void Without_a_first_step_to_take_it_does_not_open_by_itself() => Run(async () =>
    {
        var (service, defaults) = (new FakeService(), new Defaults());
        // Everything done, and the list closed or never shown: whoever had started before an update.
        foreach (var says in new[] { Sidebar(true, true), """{"getStarted":null}""" })
        {
            service.Says("/api/sidebar", says);
            var store = await Booted(service, defaults);
            Assert.Null(store.Sheet);
            store.Close();
        }
    });

    [Fact]
    public void What_was_not_read_says_nothing_of_the_first_steps() => Run(async () =>
    {
        var (service, defaults) = (new FakeService(), new Defaults());
        service.Says("/api/sidebar", "{}", System.Net.HttpStatusCode.InternalServerError);
        var store = await Booted(service, defaults);
        Assert.Null(store.Sheet);
        store.Close();
        service.Says("/api/sidebar", Sidebar(false));
        store = await Booted(service, defaults);
        Assert.IsType<GuideSheet>(store.Sheet);
        store.Close();
    });
}
