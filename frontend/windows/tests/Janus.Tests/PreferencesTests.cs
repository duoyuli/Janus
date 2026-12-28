using Janus.Base;
using Janus.Platform;
using Janus.State;
using Janus.Wire;
using static Janus.Tests.OneThread;

namespace Janus.Tests;

/// <summary>Settings › 通用 and 用量.</summary>
public sealed class PreferencesTests
{
    private const string Zones = """{"zone":"","system":"跟随系统（Asia/Shanghai）","zones":[{"id":"Asia/Shanghai","label":"Asia/Shanghai +08:00"},{"id":"America/New_York","label":"America/New_York -05:00"}]}""";

    [Theory]
    [InlineData("shang", "Asia/Shanghai")]
    [InlineData("new york", "America/New_York")]
    [InlineData("New_York ", "America/New_York")]
    [InlineData("+08", "Asia/Shanghai")]
    [InlineData("moon", null)]
    public void A_zone_is_found_by_its_name_or_its_offset(string typed, string? found) =>
        Assert.Equal(found, PreferencesStore.Matching(Json.Parse(System.Text.Encoding.UTF8.GetBytes(Zones))["zones"].Array, typed).SingleOrDefault()?["id"].Str);

    [Fact]
    public void The_zone_and_the_send_key_are_kept() => Run(async () =>
    {
        var (service, defaults) = (new FakeService(), new Defaults());
        service.Says("/api/time-zone", Zones);
        var store = new PreferencesStore(service.Store(defaults));
        Assert.Equal((SendKey.Enter, null), (store.SendKey, store.AtLogin));
        await store.LoadTimeZone();
        Assert.Equal("跟随系统（Asia/Shanghai）", store.TimeZoneShown);
        await store.SetTimeZone("Asia/Shanghai");
        Assert.Equal("Asia/Shanghai", service.Sent.Last().Body["zone"].Str);
        store.SendKey = SendKey.ControlEnter;
        Assert.Equal(SendKey.ControlEnter, new PreferencesStore(service.Store(defaults)).SendKey);
    });

    [Theory]
    [InlineData(true)]
    [InlineData(false)]
    public void Other_devices_have_a_switch_only_where_they_are_let_in(bool there) => Run(async () =>
    {
        var service = new FakeService();
        service.Says("/api/meta", """{"atWork":[],"system":{"features":{"otherDevices":THERE}}}""".Replace("THERE", there ? "true" : "false", StringComparison.Ordinal));
        service.Says("/api/other-devices", """{"enabled":true,"detail":"能看"}""");
        var root = service.Store(new Defaults());
        await root.Boot();
        var store = new PreferencesStore(root);
        await store.LoadOtherDevices();
        await store.ReadAll();
        Assert.Equal(there, store.OtherDevices is not null);
        Assert.Equal(there ? 2 : 0, service.Count("GET /api/other-devices"));
        root.Close();
    });

    private sealed class Startups : IStartup
    {
        public Startup Now { get; set; }
        public bool Refuses { get; set; }
        public void Set(bool on) => Now = Refuses ? throw new UnauthorizedAccessException("不让写") : on ? Startup.On : Startup.Off;
        public void OpenSettings() { }
    }

    [Fact]
    public void Opening_with_windows_is_what_windows_says_even_when_it_refuses()
    {
        var startup = new Startups();
        var root = new AppStore(new Api(new("http://127.0.0.1:1"), () => "token", new FakeService()), new(new NoEffects(), new(), "1", startup));
        var store = new PreferencesStore(root);
        store.OpenAtLogin(true);
        Assert.Equal(Startup.On, store.AtLogin);
        startup.Now = Startup.Blocked;
        store.LoadAtLogin();
        Assert.Equal(Startup.Blocked, store.AtLogin);
        startup.Refuses = true;
        store.OpenAtLogin(false);
        Assert.Equal(Startup.Blocked, store.AtLogin);
        Assert.Equal("没能设好开机时打开", Assert.Single(root.Problems).Problem.Context);
    }

    [Fact]
    public void The_period_picked_is_asked_for_and_comes_back() => Run(async () =>
    {
        var (service, defaults) = (new FakeService(), new Defaults());
        string? asked = null;
        service.Answers["/api/usage"] = r =>
        {
            asked = r.RequestUri!.Query;
            return (System.Net.HttpStatusCode.OK, """{"summary":{"text":"一共 10 万"}}""");
        };
        var root = service.Store(defaults);
        var store = new UsageStore(root);
        store.Copy();
        Assert.Null(service.Effects.Copied);
        await store.Pick(UsagePeriod.LastMonth);
        Assert.Contains("period=lastMonth", asked, StringComparison.Ordinal);
        store.Copy();
        Assert.Equal("一共 10 万", service.Effects.Copied);
        Assert.Equal(UsagePeriod.LastMonth, new UsageStore(service.Store(defaults)).Period);
    });
}
