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
        // Whether it was kept: its switch goes back when it was not.
        Assert.True(await store.SetOtherDevices(true));
        service.Says("/api/other-devices", """{"message":"端口被占用"}""", System.Net.HttpStatusCode.Conflict);
        Assert.False(await store.SetOtherDevices(false));
        root.Close();
    });

    [Fact]
    public void Times_are_written_in_the_zone_janus_keeps() => Run(async () =>
    {
        using var chinese = new InLanguage(AppLanguage.Chinese);
        double at = new DateTimeOffset(2026, 12, 27, 16, 30, 0, TimeSpan.Zero).ToUnixTimeMilliseconds(), now = at + 3600_000;
        var (service, told) = (new FakeService(), 0);
        var root = service.Store(new());
        root.Changed += p => told += p == nameof(AppStore.TimesChanged) ? 1 : 0;
        var store = new PreferencesStore(root);
        try
        {
            async Task Keeps(string zone, string uses)
            {
                service.Says("/api/time-zone", $$"""{"zone":"{{zone}}","using":"{{uses}}","system":"","zones":[]}""");
                await store.LoadTimeZone();
            }
            await Keeps("Asia/Tokyo", "Asia/Tokyo");
            Assert.Equal(("今天 01:30", "01:30:00", 28, TimeSpan.FromHours(9)), (Format.When(at, now), Format.Clock(at), Format.TomorrowAt(9, at).Day - 1, Format.TomorrowAt(9, at).Offset));
            await Keeps("America/New_York", "America/New_York");
            Assert.Equal(("今天 11:30", 28), (Format.When(at, now), Format.TomorrowAt(9, at).Day));
            Assert.Equal(2, told);
            await Keeps("America/New_York", "America/New_York");
            store.LookAtSystemZone();
            Assert.Equal(2, told);
            await Keeps("", "Pacific/Auckland");
            Assert.Equal(TimeZoneInfo.Local.Id, Format.Zone.Id);
        }
        finally { Format.KeepTimeIn(TimeZoneInfo.Local); }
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
        Assert.True(store.OpenAtLogin(true));
        Assert.Equal(Startup.On, store.AtLogin);
        startup.Now = Startup.Blocked;
        store.LoadAtLogin();
        Assert.Equal(Startup.Blocked, store.AtLogin);
        startup.Refuses = true;
        Assert.False(store.OpenAtLogin(false));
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
        // The numbers of one period never stand under another's name.
        service.Says("/api/usage", """{"message":"坏了"}""", System.Net.HttpStatusCode.InternalServerError);
        await store.Pick(UsagePeriod.Week);
        Assert.Equal((null, "读取用量失败"), (store.Summary.Value, store.Summary.Problem?.Context));
        service.Says("/api/usage", """{"summary":{"text":"一共 1 万"}}""");
        await store.Load();
        // Read again and failed, the same period keeps what it had.
        service.Says("/api/usage", "{}", System.Net.HttpStatusCode.InternalServerError);
        await store.Load();
        Assert.Equal("一共 1 万", store.Summary.Value?.Text);
    });
}
