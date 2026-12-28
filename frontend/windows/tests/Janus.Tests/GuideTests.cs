using Janus.Base;
using Janus.State;
using static Janus.Tests.OneThread;

namespace Janus.Tests;

/// <summary>The guide for a new Janus: when it opens by itself, and that it does so once.</summary>
public sealed class GuideTests
{
    private static string Setup(params bool[] done) =>
        $$"""{"agents":[],"byAgent":{"prompt":"帮我配置 Janus。"},"getStarted":[{{string.Join(',', done.Select(d => $$"""{"id":"agent","text":"","done":{{(d ? "true" : "false")}}}"""))}}]}""";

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
        service.Says("/api/setup", Setup(true, false));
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
        store.OpenSettings(SettingsTab.About);
        store.ReplayGuide();
        Assert.True(store is { Sheet: GuideSheet, ShowingSettings: false });
        store.CopySetupLine();
        Assert.Equal("帮我配置 Janus。", service.Effects.Copied);
        store.Close();
    });

    [Fact]
    public void A_janus_set_up_already_never_shows_it_by_itself() => Run(async () =>
    {
        var (service, defaults) = (new FakeService(), new Defaults());
        service.Says("/api/setup", Setup(true, true));
        var store = await Booted(service, defaults);
        Assert.Null(store.Sheet);
        store.Close();
        service.Says("/api/setup", Setup(false));
        store = await Booted(service, defaults);
        Assert.Null(store.Sheet);
        store.Close();
    });

    [Fact]
    public void What_was_not_read_says_nothing_of_the_first_steps() => Run(async () =>
    {
        var (service, defaults) = (new FakeService(), new Defaults());
        service.Says("/api/setup", "{}", System.Net.HttpStatusCode.InternalServerError);
        var store = await Booted(service, defaults);
        Assert.Null(store.Sheet);
        store.Close();
        service.Says("/api/setup", Setup(false));
        store = await Booted(service, defaults);
        Assert.IsType<GuideSheet>(store.Sheet);
        store.Close();
    });
}
