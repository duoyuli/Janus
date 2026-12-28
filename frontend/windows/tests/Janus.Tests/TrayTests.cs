using Janus.Platform;
using Janus.State;
using static Janus.Tests.OneThread;

namespace Janus.Tests;

public sealed class TrayTests
{
    private static AppStores Stores(FakeService service) => new(new(new("http://127.0.0.1:1"), () => "token", service), new(service.Effects, new()), null);

    [Fact]
    public void Without_a_service_only_what_needs_none_can_be_chosen() => Run(() =>
    {
        Assert.Equal((false, "Janus"), (Tray.Waits(null), Tray.Hint(null)));
        Assert.Equal([TrayDoes.Window, TrayDoes.Logs, TrayDoes.Quit], Tray.Menu(null).Where(i => i.On && i.Does is not null).Select(i => i.Does!.Value));
        return Task.CompletedTask;
    });

    [Fact]
    public void It_says_how_much_waits_and_how_much_is_at_work() => Run(async () =>
    {
        var service = new FakeService();
        var stores = Stores(service);
        await stores.Root.LoadSidebar();
        Assert.Equal("收件箱：没有待处理", Tray.Menu(stores)[0].Text);
        Assert.DoesNotContain(Tray.Menu(stores), i => i.Does is null && i != TrayItem.Line);
        service.Says("/api/inbox", """{"pending":[{"key":"r1/q","run":"r1"},{"key":"r2/q","run":"r2"}]}""");
        service.Says("/api/sidebar", """{"byState":[{"id":"working","records":[{"id":"r3","owner":"run"}]}]}""");
        await stores.Root.LoadSidebar();
        Assert.Equal((true, "Janus，2 件待处理"), (Tray.Waits(stores), Tray.Hint(stores)));
        var menu = Tray.Menu(stores);
        Assert.Equal(["收件箱：2 件待处理", "打开 Janus", "1 件事在干活", "", "新建", "新建临时对话", "设置…", "检查更新…", "打开日志", "", "退出 Janus"], menu.Select(i => i.Text));
        Assert.False(menu[2].On);
        stores.Close();
    });

    [Theory]
    [InlineData(16)]
    [InlineData(20)]
    [InlineData(32)]
    public void The_mark_stands_out_on_either_taskbar_and_its_dot_only_while_something_waits(int side)
    {
        foreach (var light in new[] { true, false })
        {
            var (plain, dotted) = (TrayMark.Draw(side, light, dot: false), TrayMark.Draw(side, light, dot: true));
            Assert.Equal(side * side * 4, plain.Length);
            // The corner is clear, the side of the arch is not.
            Assert.Equal(0, plain[3]);
            var arch = ((int)(side * 0.7) * side + (int)(side * 0.22)) * 4;
            Assert.Equal((light ? 0x1a : 0xff, 255), (plain[arch], plain[arch + 3]));
            var at = ((int)(side * 0.78) * side + (int)(side * 0.78)) * 4;
            Assert.True(dotted[at + 2] > dotted[at] && dotted[at + 3] == 255);
            Assert.Equal(plain[at + 2], plain[at]);
        }
    }

    [Fact]
    public void The_window_goes_away_once_the_person_was_told_where_janus_stays() => Run(async () =>
    {
        using var scratch = new Scratch();
        var effects = new NoEffects();
        var defaults = new Janus.Base.Defaults();
        var backend = new Backend(new(scratch.Path), new Dictionary<string, string>(), null!, _ => Task.FromResult<Janus.Base.Json?>(null), "1.0", scratch.Path);
        var model = new AppModel(backend, new(effects, defaults), _ => throw new InvalidOperationException());
        Assert.False(await model.MayPutAway());
        Assert.Equal("Janus 会在后台继续运行", effects.Asked?.Title);
        effects.Yes = true;
        Assert.True(await model.MayPutAway());
        effects.Yes = false;
        Assert.True(await model.MayPutAway());
    });

    /// <summary>What an update opens again is as it was; what the person opens, after that or because the update did not, shows its window. So does one opened at a time that says nothing sure.</summary>
    [Theory]
    [InlineData(true, 0, true)]
    [InlineData(true, 20, true)]
    [InlineData(true, 180, true)]
    [InlineData(true, 181, false)]
    [InlineData(true, 86400, false)]
    [InlineData(true, -1, false)]
    [InlineData(false, 20, false)]
    public void An_update_opens_the_app_as_it_was(bool putAway, int secondsLater, bool staysAway)
    {
        const double ended = 1.8e12;
        using var scratch = new Scratch();
        var settings = Path.Combine(scratch.Path, "settings.json");
        AppModel Opened() => new(new Backend(new(scratch.Path), new Dictionary<string, string>(), null!, _ => Task.FromResult<Janus.Base.Json?>(null), "1.0", scratch.Path),
            new(new NoEffects(), new Janus.Base.Defaults(settings)), _ => throw new InvalidOperationException());
        Assert.False(Opened().OpensPutAway(ended));
        Opened().EndForUpdate(putAway, ended);
        Assert.Equal(staysAway, Opened().OpensPutAway(ended + secondsLater * 1000));
        Assert.False(Opened().OpensPutAway(ended + 1));
    }

    /// <summary>Kept without the time, as it was before, or as something else.</summary>
    [Theory]
    [InlineData("true")]
    [InlineData("false")]
    [InlineData("\"1800000000000\"")]
    public void A_mark_without_its_time_does_not_keep_the_window_away(string kept)
    {
        using var scratch = new Scratch();
        var defaults = new Janus.Base.Defaults();
        defaults.Set("janus.updatedPutAway", Janus.Base.Json.Parse(System.Text.Encoding.UTF8.GetBytes(kept)));
        var model = new AppModel(new Backend(new(scratch.Path), new Dictionary<string, string>(), null!, _ => Task.FromResult<Janus.Base.Json?>(null), "1.0", scratch.Path),
            new(new NoEffects(), defaults), _ => throw new InvalidOperationException());
        Assert.False(model.OpensPutAway(1.8e12));
        Assert.True(defaults["janus.updatedPutAway"].IsNull);
    }
}
