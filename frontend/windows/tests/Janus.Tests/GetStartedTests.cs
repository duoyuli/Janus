using Janus.Base;
using Janus.State;
using Janus.Wire;
using static Janus.Tests.OneThread;

namespace Janus.Tests;

/// <summary>「开始使用 Janus」: where a step goes, where the list shows, and closing it and bringing it back.</summary>
public sealed class GetStartedTests
{
    private const string Open = """{"getStarted":{"title":"开始使用 Janus","count":"0 / 1","steps":[{"id":"agent","done":false,"next":true,"go":{"to":"agents"}}]}}""";

    private static GetStarted.Go? To(string go) => new GetStarted.Step(Json.Parse($$"""{"go":{{go}}}""")).To;

    [Fact]
    public void Each_step_opens_where_it_is_taken() => Run(() =>
    {
        var store = new FakeService().Store();
        store.Take(To("""{"to":"agents"}""")!);
        Assert.Equal((true, SettingsTab.Agents), (store.ShowingSettings, store.SettingsTab));
        store.Take(To("""{"to":"start","project":"p"}""")!);
        Assert.Equal((false, new Screen.Start(new("p"))), (store.ShowingSettings, store.Screen));
        store.Take(To("""{"to":"record","owner":"solo","id":"c"}""")!);
        Assert.Equal(new Screen.Record("c", Owner.Solo), store.Screen);
        store.Take(To("""{"to":"newProject"}""")!);
        Assert.IsType<NewProjectSheet>(store.Sheet);
        Assert.Null(To("null"));
        Assert.Null(To("""{"to":"somewhere"}"""));
        store.Close();
        return Task.CompletedTask;
    });

    [Fact]
    public void The_first_page_has_the_steps_itself() => Run(async () =>
    {
        var service = new FakeService();
        var store = service.Store();
        Assert.False(store.OnFirstPage);
        await store.Boot();
        Assert.True(store.OnFirstPage);
        store.Open(new Screen.Start(StartPlace.InNone));
        Assert.False(store.OnFirstPage);
        store.Close();
    });

    [Fact]
    public void Closed_it_is_gone_and_asked_for_it_is_back() => Run(async () =>
    {
        var service = new FakeService();
        service.Says("/api/sidebar", Open);
        service.Says("/api/get-started", """{"ok":true}""");
        var store = service.Store();
        await store.LoadSidebar();
        Assert.NotNull(store.Sidebar.GetStarted);
        service.Says("/api/sidebar", """{"getStarted":null}""");
        await store.CloseGetStarted();
        Assert.Null(store.Sidebar.GetStarted);
        Assert.Equal(("/api/get-started", false), (service.Sent[^1].Path, service.Sent[^1].Body["open"].Bool));

        service.Says("/api/sidebar", Open);
        store.OpenSettings(SettingsTab.General);
        await store.ShowGetStarted();
        Assert.True(store.Sidebar.GetStarted is not null && !store.ShowingSettings && store.GetStartedAsked == 1);
        Assert.True(service.Sent[^1].Body["open"].Bool);
        store.Close();
    });

    [Fact]
    public void One_the_service_refuses_stays_as_it_was_and_is_said() => Run(async () =>
    {
        var service = new FakeService();
        service.Says("/api/sidebar", Open);
        service.Says("/api/get-started", "{}", System.Net.HttpStatusCode.InternalServerError);
        var store = service.Store();
        await store.LoadSidebar();
        store.OpenSettings(SettingsTab.General);
        await store.CloseGetStarted();
        await store.ShowGetStarted();
        Assert.True(store.Sidebar.GetStarted is not null && store.ShowingSettings && store.GetStartedAsked == 0);
        store.Close();
    });
}
