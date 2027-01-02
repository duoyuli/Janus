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

    private static string View(string channel) => $$$"""{"name":"小管","talkable":true,"setup":{"step":null},"channels":{"line":"同一段对话","first":"wechat","bar":{"text":"微信 · 连接失效","lapsed":true},"rows":[{{{channel}}}]}}""";

    private static StewardChannel Of(string channel) => new StewardView(Json.Parse(View(channel))).Channels.Rows.Single();

    private const string Lapsed = """
        {"id":"wechat","name":"微信","state":"lapsed","mark":{"tone":"amber","label":"要处理"},"title":"连接失效","line":"最近收到 昨天","intro":["先看这个"],
         "disconnect":"断开","confirm":{"title":"断开微信？","text":"不再收","ok":"断开"},"problem":{"title":"微信的连接失效了","fix":"一小时后再试","actions":[{"label":"重新连接","to":{"kind":"retry"}}]},"binding":null}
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
        Assert.Equal((ChannelState.Lapsed, true, new ChannelMark(Tone.Amber, "要处理")), (lapsed.State, lapsed.Linked, lapsed.Mark));
        Assert.Equal(("微信", "最近收到 昨天", "重新连接"), (lapsed.Name, lapsed.Line, lapsed.Problem!.Actions.Single().Label));
        Assert.Null(Of("""{"state":"off","mark":null}""").Mark);
        var channels = new StewardView(Json.Parse(View(Lapsed))).Channels;
        Assert.Equal(("同一段对话", "wechat"), (channels.Line, channels.First));
        var scan = Of("""{"state":"binding","binding":{"step":"scan","qr":"https://x","qrLabel":"码","steps":["确认"]}}""");
        Assert.Equal((false, false, "https://x"), (scan.Linked, scan.Binding!.Types, scan.Binding.Scan));
        var number = Of("""{"state":"binding","binding":{"step":"code","qr":null,"codePlaceholder":"数字"}}""");
        Assert.Equal((true, null, "数字"), (number.Binding!.Types, number.Binding.Scan, number.Binding.Number));
        // One this app does not know, and a server that says nothing of it.
        Assert.Equal(ChannelState.Off, Of("""{"state":"paused"}""").State);
        Assert.Empty(new StewardView(Json.Parse("{}")).Channels.Rows);
        Assert.Equal(("微信 · 连接失效", true), new StewardView(Json.Parse(View(Lapsed))).Channels.Bar);
        Assert.Null(new StewardView(Json.Parse(View(Lapsed))).Channels.Push);
    }

    [Fact]
    public void Files_are_as_the_server_says()
    {
        var messages = new StewardView(Json.Parse("""
            {"messages":[{"id":"u1","kind":"user","text":"看看","files":[{"id":"u1/1","name":"合同.pdf","size":"14 KB","path":"/h/1.pdf","ok":true,"note":null},{"id":"u1/2","name":"大.zip","size":null,"path":null,"ok":false,"note":"没收下：太大"}]},
             {"id":"r1","kind":"reply","text":"好","files":[{"id":"sf1","name":"报告.pdf","size":"3 MB","path":"/h/报告.pdf","ok":true,"note":"已发到 Telegram"}]},{"id":"r2","kind":"reply","text":"早"}]}
            """)).Messages;
        Assert.Equal([new("合同.pdf", "14 KB", "/h/1.pdf", true, null), new("大.zip", null, null, false, "没收下：太大")], messages[0].Files);
        Assert.Equal("已发到 Telegram", messages[1].Files.Single().Note);
        Assert.Empty(messages[2].Files);
        Assert.Equal("附上文件：「合同.pdf」", new StewardDraft(Json.Parse("""{"files":"附上文件：「合同.pdf」"}""")).Files);
        Assert.Null(new StewardDraft(Json.Parse("""{"files":null}""")).Files);
        // Connected, with something to be put right in the browser.
        var barred = Of("""{"state":"connected","mark":{"tone":"amber"},"problem":{"title":"还不能发文件","actions":[{"label":"去开通","to":{"kind":"link","url":"https://open.feishu.cn/app/a"}}]}}""");
        Assert.Equal((ChannelState.Connected, Tone.Amber), (barred.State, barred.Mark!.Tone));
        Assert.Equal(new Problem.Target.Link(new("https://open.feishu.cn/app/a")), barred.Problem!.Actions.Single().Target);
    }

    [Fact]
    public void What_is_filled_in_shown_and_confirmed_is_as_the_server_says()
    {
        var off = Of("""{"state":"off","open":"连接","ways":[{"id":"bot","name":"用令牌","guide":["第一步"],"inputs":[{"key":"token","label":"令牌","placeholder":"123:ABC","secret":true,"choices":[]},{"key":"where","label":"哪个","choices":[{"value":"a","label":"甲"}]}],"button":"连接"}]}""");
        var way = off.Ways.Single();
        Assert.Equal(("bot", "连接", true), (way.Id, way.Button, way.Inputs[0].Secret));
        Assert.Equal([("a", "甲")], way.Inputs[1].Choices);
        var scan = Of("""{"state":"binding","binding":{"step":"scan","qr":"https://t.me/x","link":{"label":"打开","url":"https://t.me/x"},"say":null,"who":null}}""");
        Assert.Equal((("打开", "https://t.me/x"), null, null), (scan.Binding!.Link, scan.Binding.Say, scan.Binding.Confirm));
        var confirm = Of("""{"state":"binding","binding":{"step":"confirm","who":{"name":"小明","confirm":"是我"}}}""");
        Assert.Equal("是我", confirm.Binding!.Confirm);
        var push = ChannelPush.Of(Json.Parse("""{"label":"发到","line":"这些","value":"wechat","name":"微信","choices":[{"value":"wechat","label":"微信"}]}"""));
        Assert.Equal(("wechat", "微信"), (push.To, push.Choices.Single().Name));
    }

    [Fact]
    public void What_was_filled_in_goes_with_connecting() => Run(async () =>
    {
        var (service, store) = await Opened("""{"id":"telegram","state":"off","ways":[{"id":"bot","inputs":[{"key":"token"}]}]}""");
        var channel = store.View!.Channels.Rows.Single();
        const string Bot = At + "/channels/telegram";
        service.Says(Bot + "/connect", "{}");
        service.Says(Bot + "/confirm", "{}");
        await store.ConnectChannel(channel, channel.Ways.Single(), new Dictionary<string, string> { ["token"] = "1:x" });
        await store.ConfirmChannel(channel);
        Assert.Contains(service.Sent, s => s.Path == Bot + "/connect" && s.Body == Json.Parse("""{"way":"bot","given":{"token":"1:x"}}"""));
        Assert.Contains($"POST {Bot}/confirm", service.Asked);
    });

    [Fact]
    public void The_way_picked_is_the_one_connected_by() => Run(async () =>
    {
        var (service, store) = await Opened("""{"id":"feishu","state":"off","ways":[{"id":"scan","inputs":[]},{"id":"app","inputs":[{"key":"app"},{"key":"secret","secret":true}]}]}""");
        var channel = store.View!.Channels.Rows.Single();
        const string Bot = At + "/channels/feishu";
        service.Says(Bot + "/connect", "{}");
        await store.ConnectChannel(channel, channel.Ways[1], new Dictionary<string, string> { ["app"] = "cli_1", ["secret"] = "s" });
        Assert.Contains(service.Sent, s => s.Path == Bot + "/connect" && s.Body == Json.Parse("""{"way":"app","given":{"app":"cli_1","secret":"s"}}"""));
        // What is left to do is done elsewhere, and then a number is sent: nothing to scan.
        var number = Of("""{"state":"binding","binding":{"step":"scan","qr":null,"link":{"label":"打开","url":"https://open.feishu.cn/app"},"say":{"label":"数字","text":"012345"}}}""");
        Assert.Equal((null, ("数字", "012345")), (number.Binding!.Scan, number.Binding.Say));
    });

    [Fact]
    public void Connecting_again_lets_them_choose_how()
    {
        static StewardChannel With(string ways) => Of($$"""{"id":"feishu","state":"lapsed","ways":[{{ways}}]}""");
        const string Scan = """{"id":"scan","inputs":[]}""", App = """{"id":"app","inputs":[{"key":"app"}]}""";
        Assert.False(With(Scan).Chooses(null));
        Assert.True(With(App).Chooses(null));
        // Two to pick from, whichever they picked last and though the plain one asks for nothing.
        var two = With($"{Scan},{App}");
        Assert.All<string?>([null, "scan", "app", "gone"], way => Assert.True(two.Chooses(way)));
        Assert.Equal(("scan", "app", "scan"), (two.Way(null)!.Id, two.Way("app")!.Id, two.Way("gone")!.Id));
        Assert.Null(With("").Way(null));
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
