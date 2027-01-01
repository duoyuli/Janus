using System.Net;
using Janus.Base;
using Janus.State;
using Janus.Wire;
using static Janus.Tests.OneThread;

namespace Janus.Tests;

/// <summary>The chat apps and the steward: how the connection stands, and each step of making it and letting it go.</summary>
public sealed class StewardChannelTests
{
    private const string At = "/api/steward", Phone = At + "/channels/wechat";

    private static string View(string channel) => $$"""{"name":"小管","talkable":true,"setup":{"step":null},"channels":{"bar":{"text":"微信 · 连接失效","lapsed":true},"rows":[{{channel}}]}}""";

    private static StewardChannel Of(string channel) => new StewardView(Json.Parse(View(channel))).Channels.Rows.Single();

    private const string Lapsed = """
        {"id":"wechat","state":"lapsed","tone":"amber","title":"连接失效","line":"不再有效","note":"一小时后再试","rows":[],"about":{"text":"同一段对话"},"otherRuns":"别的任务","intro":["先看这个"],
         "button":"重新连接","disconnect":"断开","confirm":{"title":"断开微信？","text":"不再收","ok":"断开"},"problem":null,"binding":null}
        """;

    private static async Task<(FakeService, StewardStore)> Opened(string channel)
    {
        var service = new FakeService();
        service.Says(At, View(channel));
        var store = new StewardStore(service.Store());
        await store.Load();
        return (service, store);
    }

    [Fact]
    public void The_view_says_how_it_stands()
    {
        var lapsed = Of(Lapsed);
        Assert.Equal((ChannelState.Lapsed, true, Tone.Amber), (lapsed.State, lapsed.Linked, lapsed.Tone));
        Assert.Equal(["一小时后再试", "同一段对话", "别的任务"], lapsed.Notes);
        var scan = Of("""{"state":"binding","binding":{"step":"scan","qr":"https://x","qrLabel":"码","steps":["确认"]}}""");
        Assert.Equal((false, false, "https://x"), (scan.Linked, scan.Binding!.Types, scan.Binding.Scan));
        var number = Of("""{"state":"binding","binding":{"step":"code","qr":null,"codePlaceholder":"数字"}}""");
        Assert.Equal((true, null, "数字"), (number.Binding!.Types, number.Binding.Scan, number.Binding.Number));
        // One this app does not know, and a server that says nothing of it.
        Assert.Equal(ChannelState.Off, Of("""{"state":"paused"}""").State);
        Assert.Empty(new StewardView(Json.Parse("{}")).Channels.Rows);
        Assert.Equal(("微信 · 连接失效", true), new StewardView(Json.Parse(View(Lapsed))).Channels.Bar);
    }

    [Fact]
    public void Each_step_is_asked_of_the_server_and_the_view_read_again() => Run(async () =>
    {
        var (service, store) = await Opened("""{"id":"wechat","state":"off"}""");
        var channel = store.View!.Channels.Rows.Single();
        service.Says(Phone + "/connect", "{}");
        service.Says(Phone + "/pin", "{}");
        service.Says(Phone + "/cancel", "{}");
        await store.ConnectChannel(channel);
        await store.ChannelNumber(channel, "246810");
        await store.CancelChannel(channel);
        Assert.Equal(["POST /api/steward/channels/wechat/connect", "POST /api/steward/channels/wechat/pin", "POST /api/steward/channels/wechat/cancel"], service.Asked.Where(a => a.StartsWith("POST", StringComparison.Ordinal)));
        Assert.Contains(service.Sent, s => s.Path == Phone + "/pin" && s.Body == Json.Parse("""{"code":"246810"}"""));
        Assert.Equal(4, service.Count("GET /api/steward"));
        service.Says(Phone + "/connect", """{"message":"先设置好管家"}""", HttpStatusCode.BadRequest);
        await store.ConnectChannel(channel);
        Assert.Equal("没开始连接", store.Root.Problems[^1].Problem.Context);
    });

    [Fact]
    public void Disconnecting_asks_first_in_the_servers_words() => Run(async () =>
    {
        var (service, store) = await Opened(Lapsed);
        service.Says(Phone, "{}");
        await store.DisconnectChannel(store.View!.Channels.Rows.Single());
        Assert.Equal(0, service.Count("DELETE /api/steward/channels/wechat"));
        service.Effects.Yes = true;
        await store.DisconnectChannel(store.View!.Channels.Rows.Single());
        Assert.Equal(1, service.Count("DELETE /api/steward/channels/wechat"));
    });

    [Fact]
    public void Going_to_it_opens_the_settings_there() => Run(async () =>
    {
        var (_, store) = await Opened("""{"id":"wechat","state":"off"}""");
        store.OpenChannels();
        Assert.Equal((true, SettingsTab.Steward), (store.ChannelsSought, store.Root.SettingsTab));
    });
}
