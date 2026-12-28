using System.Net;
using Janus.Base;
using Janus.State;
using Janus.Wire;
using static Janus.Tests.OneThread;

namespace Janus.Tests;

/// <summary>The person's WeChat and the steward: how the connection stands, and each step of making it and letting it go.</summary>
public sealed class StewardWechatTests
{
    private const string At = "/api/steward", Phone = At + "/wechat";

    private static string View(string wechat) => $$"""{"name":"小管","talkable":true,"setup":{"step":null},"wechat":{{wechat}}}""";

    private const string Lapsed = """
        {"state":"lapsed","tone":"amber","title":"连接失效","line":"不再有效","note":"一小时后再试","rows":[],"about":{"text":"同一段对话"},"otherRuns":"别的任务","intro":["先看这个"],
         "button":"重新连接","disconnect":"断开","confirm":{"title":"断开微信？","text":"不再收","ok":"断开"},"problem":null,"binding":null}
        """;

    private static async Task<(FakeService, StewardStore)> Opened(string wechat)
    {
        var service = new FakeService();
        service.Says(At, View(wechat));
        var store = new StewardStore(service.Store());
        await store.Load();
        return (service, store);
    }

    [Fact]
    public void The_view_says_how_it_stands()
    {
        var lapsed = new StewardView(Json.Parse(View(Lapsed))).Wechat;
        Assert.Equal((WechatState.Lapsed, true, Tone.Amber), (lapsed.State, lapsed.Linked, lapsed.Tone));
        Assert.Equal(["一小时后再试", "同一段对话", "别的任务"], lapsed.Notes);
        var scan = new StewardView(Json.Parse(View("""{"state":"binding","binding":{"step":"scan","qr":"https://x","qrLabel":"码","steps":["确认"]}}"""))).Wechat;
        Assert.Equal((false, false, "https://x"), (scan.Linked, scan.Binding!.Types, scan.Binding.Scan));
        var number = new StewardView(Json.Parse(View("""{"state":"binding","binding":{"step":"code","qr":null,"codePlaceholder":"数字"}}"""))).Wechat;
        Assert.Equal((true, null, "数字"), (number.Binding!.Types, number.Binding.Scan, number.Binding.Number));
        // One this app does not know, and a server that says nothing of it.
        Assert.Equal(WechatState.Off, new StewardView(Json.Parse(View("""{"state":"paused"}"""))).Wechat.State);
        Assert.Equal(WechatState.Off, new StewardView(Json.Parse("{}")).Wechat.State);
    }

    [Fact]
    public void Each_step_is_asked_of_the_server_and_the_view_read_again() => Run(async () =>
    {
        var (service, store) = await Opened("""{"state":"off"}""");
        service.Says(Phone + "/connect", "{}");
        service.Says(Phone + "/pin", "{}");
        service.Says(Phone + "/cancel", "{}");
        await store.ConnectWechat();
        await store.WechatNumber("246810");
        await store.CancelWechat();
        Assert.Equal(["POST /api/steward/wechat/connect", "POST /api/steward/wechat/pin", "POST /api/steward/wechat/cancel"], service.Asked.Where(a => a.StartsWith("POST", StringComparison.Ordinal)));
        Assert.Contains(service.Sent, s => s.Path == Phone + "/pin" && s.Body == Json.Parse("""{"code":"246810"}"""));
        Assert.Equal(4, service.Count("GET /api/steward"));
        service.Says(Phone + "/connect", """{"message":"先设置好管家"}""", HttpStatusCode.BadRequest);
        await store.ConnectWechat();
        Assert.Equal("没开始连接", store.Root.Problems[^1].Problem.Context);
    });

    [Fact]
    public void Disconnecting_asks_first_in_the_servers_words() => Run(async () =>
    {
        var (service, store) = await Opened(Lapsed);
        service.Says(Phone, "{}");
        await store.DisconnectWechat(store.View!.Wechat);
        Assert.Equal(0, service.Count("DELETE /api/steward/wechat"));
        service.Effects.Yes = true;
        await store.DisconnectWechat(store.View!.Wechat);
        Assert.Equal(1, service.Count("DELETE /api/steward/wechat"));
    });

    [Fact]
    public void Going_to_it_opens_the_settings_there() => Run(async () =>
    {
        var (_, store) = await Opened("""{"state":"off"}""");
        store.OpenWechat();
        Assert.Equal((true, SettingsTab.Steward), (store.WechatSought, store.Root.SettingsTab));
    });
}
