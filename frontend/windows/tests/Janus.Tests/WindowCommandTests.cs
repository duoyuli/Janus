using Janus.Base;
using Janus.State;
using Janus.Wire;
using static Janus.Tests.OneThread;

namespace Janus.Tests;

/// <summary>What the menu and the keys do, and when: what does not apply to the page shown does nothing.</summary>
public sealed class WindowCommandTests
{
    private const string Task = """{"seq":2,"live":true,"run":{"kind":"goal","status":"running","paused":false},"members":[{"id":"lead"}],"actions":{"pause":{"ok":true},"cancel":{"ok":true}}}""";

    private static WindowCommand At(string keys) => WindowCommand.All.Single(c => c.Keys == keys);

    private static WindowCommand Named(AppStores s, string label) => WindowCommand.All.Single(c => c.Label(s) == label);

    private static AppStores Stores(FakeService service)
    {
        service.Says("/api/runs/r1", """{"run":{"snapshot":{"members":[{"id":"lead","name":"林舟","lead":true}]}},"seq":2,"live":true}""");
        service.Says("/api/runs/r1/view", Task);
        service.Says("/api/runs/r1/actions", "{}");
        return new(service.Api, new(service.Effects, new()), null);
    }

    private static async Task<AppStores> Opened(FakeService service, string view = Task)
    {
        var stores = Stores(service);
        service.Says("/api/runs/r1/view", view);
        stores.Root.Open(new Screen.Record("r1", Owner.Run));
        await Until(() => stores.Records.Shown?.Loaded == true, "the task");
        return stores;
    }

    [Fact]
    public void Each_key_does_one_thing()
    {
        var keys = WindowCommand.All.Select(c => c.Keys).Where(k => k.Length > 0).ToList();
        Assert.Equal(keys.Distinct(), keys);
        // On many keyboards Ctrl+Alt types a letter.
        Assert.DoesNotContain(keys, k => k.Contains("Ctrl+Alt", StringComparison.Ordinal));
        // Before the service answers the menu says them all the same.
        Assert.Equal("暂停", At("Ctrl+Shift+P").Label(null));
    }

    /// <summary>Settings › 通用 › 全部快捷键 is made of the same tables.</summary>
    [Fact]
    public void The_list_of_keys_has_them_all()
    {
        var lines = Enum.GetValues<KeyList.Part>().SelectMany(KeyList.Lines).ToList();
        var listed = lines.SelectMany(l => l.Keys).ToList();
        Assert.Equal(WindowCommand.All.Select(c => c.Keys).Where(k => k.Length > 0).Concat(PageKey.All.Select(k => k.Keys)).Order(), listed.Order());
        Assert.Equal(typeof(PageKey).GetFields().Where(f => f.FieldType == typeof(PageKey)).Select(f => f.GetValue(null)), PageKey.All);
        Assert.All(Enum.GetValues<KeyList.Part>(), p => Assert.NotEmpty(KeyList.Lines(p)));
        Assert.All(lines, l => Assert.False(l.Title.Length == 0 || l.Title.EndsWith('…'), l.Title));
        Assert.Equal(["Alt+←", "Alt+→"], lines.Single(l => l.Title == "返回、前进").Keys);
        Assert.Equal(("有审批或提问，并且输入框空着时", "Ctrl+Backspace"), lines.Where(l => l.Title == "拒绝这一次").Select(l => (l.When, l.Keys.Single())).Single());
    }

    [Fact]
    public void The_panel_opens_closes_and_takes_the_page() => Run(async () =>
    {
        var stores = await Opened(new());
        var panel = stores.Records.Shown!.Panel;
        Assert.False(At("Ctrl+Shift+M").On(stores));
        At("Ctrl+2").Run(stores);
        Assert.IsType<PanelTab.Plan>(panel.Open);
        Assert.True(At("Ctrl+Shift+M").On(stores));
        At("Ctrl+Shift+M").Run(stores);
        Assert.Equal((true, "右侧面板和对话并排"), (panel.Full, At("Ctrl+Shift+M").Label(stores)));
        At("Ctrl+2").Run(stores);
        Assert.Null(panel.Open);
        // The settings lie over it.
        stores.Root.OpenSettings();
        Assert.DoesNotContain(WindowCommand.All, c => c.Keys is "Ctrl+1" or "Ctrl+2" or "Ctrl+3" or "Ctrl+Shift+P" or "Ctrl+Shift+E" && c.On(stores));
        stores.Close();
    });

    [Fact]
    public void A_task_that_waits_has_no_panel_and_a_page_of_none_nothing_to_do() => Run(async () =>
    {
        var waiting = await Opened(new(), """{"seq":2,"live":true,"run":{"kind":"goal","status":"queued"},"actions":{"cancel":{"ok":true}}}""");
        Assert.False(At("Ctrl+1").On(waiting));
        Assert.True(Named(waiting, "停止任务…").On(waiting));
        waiting.Root.Open(new Screen.Inbox());
        Assert.All(WindowCommand.All.Where(c => c.Place == WindowCommand.Places.Task), c => Assert.False(c.On(waiting)));
        waiting.Close();
    });

    [Fact]
    public void The_task_is_paused_and_stopped_as_the_server_allows() => Run(async () =>
    {
        var service = new FakeService();
        var stores = await Opened(service);
        IEnumerable<string> Sent() => service.Sent.Where(s => s.Path.EndsWith("/actions", StringComparison.Ordinal)).Select(s => s.Body["type"].Str);
        At("Ctrl+Shift+P").Run(stores);
        await Until(() => Sent().Any(), "the pause");
        Assert.Equal(["pause"], Sent());
        // Nothing was answered to the question: nothing is stopped.
        Named(stores, "停止任务…").Run(stores);
        await System.Threading.Tasks.Task.Delay(30);
        Assert.Equal(("停止这个任务？", 1), (service.Effects.Asked!.Title, Sent().Count()));
        // What the server does not allow is off, and a turn that cannot be stopped is not named.
        Assert.False(Named(stores, "删除任务…").On(stores));
        Assert.False(Named(stores, "从中断处继续").On(stores));
        Assert.DoesNotContain(WindowCommand.All, c => c.Label(stores) is null && c.On(stores));

        service.Says("/api/runs/r1/view", """{"seq":3,"live":true,"run":{"kind":"goal","status":"running","paused":true},"members":[{"id":"lead"}],"actions":{"resume":{"ok":true}},"sessions":{"member:lead":{"mode":{"enabled":true,"buttons":[{"act":"interrupt","label":"停止这一轮"}]}}}}""");
        await stores.Records.Shown!.Reread();
        Assert.Equal("继续", At("Ctrl+Shift+P").Label(stores));
        Assert.True(Named(stores, "停止这一轮").On(stores));
        stores.Close();
    });

    [Fact]
    public void On_the_stewards_page_the_panel_is_the_stewards() => Run(() =>
    {
        var stores = Stores(new());
        stores.Root.Open(new Screen.Steward());
        stores.Steward.Tab = null;
        Assert.False(At("Ctrl+Shift+M").On(stores));
        stores.Steward.Tab = StewardTab.Activity;
        At("Ctrl+Shift+M").Run(stores);
        Assert.True(stores.Steward.Full);
        stores.Close();
        return System.Threading.Tasks.Task.CompletedTask;
    });
}
