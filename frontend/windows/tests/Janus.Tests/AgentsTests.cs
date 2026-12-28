using System.Net;
using Janus.Base;
using Janus.State;
using Janus.Wire;
using static Janus.Tests.OneThread;

namespace Janus.Tests;

/// <summary>Settings › Agent: signing in, the runtimes, the editor; and Settings › 权限: what of the person's folder agents do not see.</summary>
public sealed class AgentsTests
{
    private const string Meta = """
        {"version":"0","atWork":[],"kinds":[
          {"id":"claude","name":"Claude Code","auths":[{"id":"account","label":"账号","login":true},{"id":"apikey","label":"API","env":true},{"id":"import","label":"带过来"}]},
          {"id":"grok","name":"Grok","unavailable":"装不了","auths":[]},
          {"id":"codex","name":"Codex","auths":[{"id":"chatgpt","label":"ChatGPT","login":true},{"id":"apikey","label":"API Key"}]}]}
        """;

    private static string Setup(string agent) => $$"""{"agents":[{"id":"c1","name":"小克","kind":"claude","auth":"account",{{agent}}}],"employees":[],"projects":[],"presets":[]}""";

    private static async Task<(FakeService, AppStore, AgentsStore)> With(string agent)
    {
        var service = new FakeService();
        service.Says("/api/meta", Meta);
        service.Says("/api/setup", Setup(agent));
        foreach (var path in new[] { "login", "login/cancel", "check" }) service.Says($"/api/agents/c1/{path}", "{}");
        var store = service.Store();
        var agents = new AgentsStore(store);
        await store.Boot();
        return (service, store, agents);
    }

    [Fact]
    public void A_sign_in_that_changes_a_shared_account_starts_only_once_the_person_agreed() => Run(async () =>
    {
        var (service, _, agents) = await With("""
            "phase":"logged_out","loginLine":{"confirm":{"title":"登录 Google 账号？","text":"所有 Agent 一起变","ok":"登录"}}
            """);
        await agents.Login("c1");
        Assert.Equal(("登录 Google 账号？", "所有 Agent 一起变"), (service.Effects.Asked?.Title, service.Effects.Asked?.Text));
        Assert.Equal(0, service.Count("POST /api/agents/c1/login"));
        service.Effects.Yes = true;
        await agents.Login("c1");
        Assert.True(service.Sent.Single(s => s.Path == "/api/agents/c1/login").Body["confirmed"].Truthy);
    });

    [Fact]
    public void A_sign_in_of_its_own_asks_nothing_and_a_refusal_is_told() => Run(async () =>
    {
        var (service, store, agents) = await With("""
            "phase":"logged_out","loginLine":{"text":"还没有登录"}
            """);
        await agents.Login("c1");
        Assert.Null(service.Effects.Asked);
        Assert.False(service.Sent.Single(s => s.Path == "/api/agents/c1/login").Body["confirmed"].Truthy);
        Assert.StartsWith("已开始登录", store.Toast, StringComparison.Ordinal);
        service.Says("/api/agents/c1/login", """{"message":"正在登录同一个账号"}""", HttpStatusCode.BadRequest);
        await agents.Login("c1");
        Assert.Equal("正在登录同一个账号", Assert.Single(store.Problems).Problem.Title);
    });

    [Theory]
    [InlineData("https://claude.com/login", true)]
    [InlineData("http://claude.com/login", false)]
    [InlineData("file:///C:/x.exe", false)]
    [InlineData("", false)]
    public void Only_a_makers_secure_page_is_opened(string link, bool opens) =>
        Assert.Equal(opens, Json.Of(("loginLink", link)).LoginPage() is not null);

    [Fact]
    public void A_check_that_ended_says_how_and_one_already_done_does_not() => Run(async () =>
    {
        var (service, store, _) = await With("""
            "phase":"checking","checkNote":"小克 可以用了"
            """);
        Assert.Null(store.Toast);
        service.Says("/api/setup", Setup("""
            "phase":"ok","checkNote":"小克 可以用了"
            """));
        await store.LoadSetup();
        Assert.Equal("小克 可以用了", store.Toast);
    });

    private static string Runtime(string job, string line) => $$"""{"runtimes":[{"id":"claude","name":"Claude Code","current":"1.0","latest":"2.0","versions":[],"job":{{job}},"line":{{line}}}]}""";

    [Fact]
    public void An_install_the_person_asked_for_says_how_it_ended_and_an_automatic_one_is_said_once() => Run(async () =>
    {
        var (service, store, agents) = await With("""
            "phase":"ok"
            """);
        service.Says("/api/runtimes", Runtime("""{"action":"install","state":"running","detail":""}""", """{"state":"installing","running":true}"""));
        await agents.LoadRuntimes();
        service.Says("/api/runtimes", Runtime("""{"action":"install","state":"error","detail":"没能下载"}""", """{"state":"failed"}"""));
        await agents.LoadRuntimes();
        Assert.Equal("Claude Code：没能下载", store.Toast);

        service.Says("/api/runtimes", Runtime("""{"action":"auto","state":"ok","detail":""}""", """{"state":"autoUpdated","word":"已自动更新","autoUpdated":{"key":"claude 2.0"}}"""));
        await agents.LoadRuntimes();
        Assert.Equal("已自动更新", agents.Runtime("claude")!.Word(agents.SeenUpdates));
        agents.Leave();
        Assert.Equal((null, "idle"), (agents.Runtime("claude")!.Word(agents.SeenUpdates), agents.Runtime("claude")!.State(agents.SeenUpdates)));
        Assert.Null(agents.Runtime("grok"));
    });

    /// <summary>Not read at first, the page has why to show, and reads them once asked to again.</summary>
    [Fact]
    public void Runtimes_not_read_say_why() => Run(async () =>
    {
        var (service, store, agents) = await With("""
            "phase":"ok"
            """);
        service.Says("/api/runtimes", """{"message":"坏了"}""", System.Net.HttpStatusCode.InternalServerError);
        await agents.LoadRuntimes();
        Assert.Equal(("坏了", "读取运行组件失败"), (agents.Runtimes.Problem!.Title, agents.Runtimes.Problem.Context));
        Assert.Empty(store.Problems);
        service.Says("/api/runtimes", Runtime("null", "{}"));
        await agents.LoadRuntimes();
        Assert.NotNull(agents.Runtime("claude"));
        Assert.Null(agents.Runtimes.Problem);
    });

    [Fact]
    public void A_version_chosen_goes_to_the_service_as_its_entry_says() => Run(async () =>
    {
        var (service, _, agents) = await With("""
            "phase":"ok"
            """);
        service.Says("/api/runtimes", """{"runtimes":[]}""");
        service.Says("/api/runtimes/claude/use", "{}");
        service.Says("/api/runtimes/claude/reinstall", "{}");
        await agents.Choose("claude", Json.Of(("action", "use"), ("version", "1.0")));
        await agents.Choose("claude", Json.Of(("action", "reinstall")));
        Assert.Equal("1.0", service.Sent.Single(s => s.Path == "/api/runtimes/claude/use").Body["version"].Str);
        Assert.Equal(1, service.Count("POST /api/runtimes/claude/reinstall"));
    });

    // MARK: The editor

    [Fact]
    public void One_kinds_keys_stay_out_of_anothers_and_the_persons_words_go_along() => Run(async () =>
    {
        var (_, store, _) = await With("""
            "phase":"ok"
            """);
        var edit = new AgentEdit(store, new(null, "claude"));
        Assert.Equal(("account", false), (edit.Auth["id"].Str, edit.Dirty));
        Assert.Equal(["claude", "codex"], edit.Kinds.Select(k => k["id"].Str));
        edit.PickAuth("apikey");
        edit.Write("envText", "ANTHROPIC_AUTH_TOKEN=a");
        edit.Write("name", "我的");
        edit.Write("prompt", "说中文");
        edit.PickKind("codex");
        Assert.Equal(("chatgpt", "", "我的", "说中文"), (edit.Draft["auth"].Str, edit.Draft["envText"].Str, edit.Draft["name"].Str, edit.Draft["prompt"].Str));
        edit.PickKind("claude");
        edit.PickAuth("apikey");
        Assert.Equal("ANTHROPIC_AUTH_TOKEN=a", edit.Draft["envText"].Str);
        Assert.True(edit.Dirty);
    });

    [Fact]
    public void A_suggested_id_is_no_change_and_never_replaces_the_persons() => Run(async () =>
    {
        var (service, store, _) = await With("""
            "phase":"ok"
            """);
        service.Says("/api/agents/new-id", """{"id":"claude-2"}""");
        var edit = new AgentEdit(store, new(null, "claude"));
        await edit.SuggestId();
        Assert.Equal(("claude-2", false), (edit.Draft["newId"].Str, edit.Dirty));
        edit.WriteId("mine");
        await edit.SuggestId();
        Assert.Equal(("mine", true), (edit.Draft["newId"].Str, edit.Dirty));
    });

    [Fact]
    public void Saving_sends_only_the_keys_typed_and_then_checks_or_signs_in() => Run(async () =>
    {
        var (service, store, agents) = await With("""
            "phase":"unchecked"
            """);
        service.Says("/api/setup/agents", """{"id":"c1","name":"小克"}""");
        store.Show(new AgentSheet("c1"));
        var edit = new AgentEdit(store, new("c1"));
        edit.WriteSecret("apiKey", "k");
        edit.WriteSecret("other", "");
        Assert.True(edit.Dirty);
        Assert.True(await edit.Save(agents));
        var sent = service.Sent.Single(s => s.Path == "/api/setup/agents").Body;
        Assert.Equal(("k", true), (sent["apiKey"].Str, sent["other"].IsNull));
        Assert.Null(store.Sheet);
        Assert.Equal((1, 0), (service.Count("POST /api/agents/c1/check"), service.Count("POST /api/agents/c1/login")));

        service.Says("/api/setup", Setup("""
            "phase":"logged_out"
            """));
        await new AgentEdit(store, new("c1")).Save(agents);
        Assert.Equal((1, 1), (service.Count("POST /api/agents/c1/check"), service.Count("POST /api/agents/c1/login")));
    });

    [Fact]
    public void What_the_service_does_not_take_keeps_the_editor_open() => Run(async () =>
    {
        var (service, store, agents) = await With("""
            "phase":"unchecked"
            """);
        service.Says("/api/setup/agents", """{"message":"密钥不对"}""", HttpStatusCode.BadRequest);
        store.Show(new AgentSheet("c1"));
        Assert.False(await new AgentEdit(store, new("c1")).Save(agents));
        Assert.Equal(("agent c1", "agent c1"), (store.Sheet?.Id, Assert.Single(store.Problems).Sheet));
        Assert.Equal(0, service.Count("POST /api/agents/c1/check"));
    });

    [Fact]
    public void Private_values_are_read_when_the_editor_opens_and_never_over_what_was_typed() => Run(async () =>
    {
        var (service, store, _) = await With("""
            "phase":"ok","env":{"KEY":null},"envText":"KEY"
            """);
        service.Says("/api/agents/c1/env", """{"envText":"KEY=secret"}""");
        var edit = new AgentEdit(store, new("c1"));
        await edit.ReadValues();
        Assert.Equal(("KEY=secret", false), (edit.Draft["envText"].Str, edit.Dirty));

        var typed = new AgentEdit(store, new("c1"));
        typed.Write("envText", "KEY\nA=1");
        await typed.ReadValues();
        Assert.Equal("KEY\nA=1", typed.Draft["envText"].Str);

        service.Says("/api/agents/c1/env", "{}", HttpStatusCode.Forbidden);
        var unread = new AgentEdit(store, new("c1"));
        await unread.ReadValues();
        Assert.Equal((true, "KEY"), (unread.ValuesUnread, unread.Draft["envText"].Str));
    });

    // MARK: 不带给 Agent 的路径

    [Fact]
    public void The_hidden_paths_are_listed_by_why_and_changed_as_a_whole() => Run(async () =>
    {
        var service = new FakeService();
        const string now = """{"hidden":[{"path":".claude","why":"agent","here":true},{"path":".pi","why":"agent","here":false},{"path":"gone","why":"custom","here":false}],"defaults":false,"janus":[".janus"]}""";
        service.Says("/api/host-env", now);
        var store = new HostEnvStore(service.Store());
        await store.Load();
        Assert.Equal([(HostEnvStore.Why.Agent, ".claude"), (HostEnvStore.Why.Custom, "gone")], store.Groups.SelectMany(g => g.Paths.Select(p => (g.Why, p["path"].Str))));
        await store.Hide([".claude"]);
        await store.Hide([]);
        Assert.DoesNotContain(service.Sent, s => s.Path == "/api/host-env");
        // Several at once are one change, as picked: the server makes them the folder's own.
        await store.Hide([@"C:\Users\a\.aws", ".pi", @"C:\Users\a\.npmrc"]);
        Assert.Equal([".claude", ".pi", "gone", @"C:\Users\a\.aws", @"C:\Users\a\.npmrc"], Assert.Single(service.Sent, s => s.Path == "/api/host-env").Body["paths"].Strings);
        await store.Show("gone");
        Assert.Equal([".claude", ".pi"], service.Sent.Last().Body["paths"].Strings);
        await store.Defaults();
        Assert.True(service.Sent.Last().Body["paths"].IsNull);
    });
}
