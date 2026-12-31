using System.Net;
using Janus.Base;
using Janus.State;
using Janus.Wire;
using static Janus.Tests.OneThread;

namespace Janus.Tests;

/// <summary>Where the steward reads: adding and changing sources, connecting accounts, and the plans to tidy a folder.</summary>
public sealed class StewardSourcesTests
{
    private const string At = "/api/steward", Connect = At + "/connect";

    private const string View = """
        {"name":"小管","setup":{"step":"sources",
          "parts":[{"title":"这台电脑","how":"每 15 分钟看一遍","sources":["f","s"],"items":[
             {"kind":"folder","preset":null,"name":"文件夹…","sub":"读里面的文件","added":false,"source":null},
             {"kind":"sessions","name":"Agent 会话","sub":"加另一个账号的目录…","added":false,"source":"s"},
             {"kind":"notifications","name":"系统通知","sub":"你选的应用"}]},
            {"title":"账号","how":"h","sources":["g"],"items":[{"kind":"connector","preset":"github","name":"GitHub","sub":"再加一个账号","added":false}]}],
          "presets":[
            {"preset":"github","title":"连接 GitHub","lead":"只读","say":[{"k":"读","v":"通知"}],"steps":[{"key":"about","label":"看清楚"},{"key":"login","label":"登录"},{"key":"want","label":"想收什么"},{"key":"preview","label":"预览"}]},
            {"preset":"gmail","title":"连接 Gmail","steps":[{"key":"about","label":"看清楚"},{"key":"password","label":"应用专用密码"},{"key":"want","label":"想收什么"},{"key":"preview","label":"预览"}]},
            {"preset":"custom","title":"添加","steps":[{"key":"address","label":"地址"},{"key":"check","label":"检测"},{"key":"tools","label":"工具"},{"key":"use","label":"怎么用"}]}]},
         "messages":[],"talkable":true,"look":{"busy":false,"label":"现在收一遍"},"sessions":{"pick":"选目录"},
         "today":{"tidyPlans":[{"id":"p","title":"收拾下载","why":"装过了","source":"下载","sourceId":"f","at":"今天","line":"3 项","count":3,"keeps":["不永久删除"],
            "groups":[{"name":"安装包","line":"1 项","changes":[{"index":0,"kind":"trash","line":"旧.dmg"}]},
                      {"name":"截图","line":"2 项","changes":[{"index":1,"kind":"mkdir","line":"截图"},{"index":2,"kind":"move","line":"a.png"}]}]}]},
         "sources":[
          {"id":"f","kind":"folder","name":"下载","enabled":true,"path":"/d","line":"3 条","records":[],"janus":[],"connector":null,
           "tidy":{"every":"weekly","choices":[{"every":"off","label":"不收拾"},{"every":"weekly","label":"每周"}],"line":"上次看过","busy":true,"note":"n"}},
          {"id":"s","kind":"sessions","name":"Agent 会话","enabled":true,"line":"9 条","records":[{"of":"claude","path":"/c","agent":"Claude Code"},{"of":"codex","path":"/x","agent":"Codex"}],
           "janus":[{"of":"solos","label":"对话","reads":"你说的话","on":true},{"of":"runs","label":"任务","reads":"目标","on":false}],"connector":null,"tidy":null,"problem":{"title":"读不了"},"sessions":{"count":2,"line":"存了 2 个会话","note":"n"}},
          {"id":"g","kind":"connector","name":"GitHub","enabled":true,"line":"2 条","records":[],"janus":[],"tidy":null,
           "connector":{"preset":"github","status":{"kind":"newTools","alert":true,"problem":{"title":"受限"}},"use":null,"want":{"text":"提到我的","default":"d","note":"n"},
            "every":{"every":"5m","label":"多久收一次","choices":[{"every":"5m","label":"每 5 分钟"}],"note":"n"},
            "today":{"line":"今天收进 2 条","skipped":[{"key":"k","title":"CI 过了","reason":"不用管","when":"今天","collectKind":"以后收这类"}],"skippedNote":"n"},
            "recent":[{"title":"修好了","meta":"m","link":"https://github.com/a/b/pull/1"},{"title":"怪的","meta":"m","link":"file:///C:/Windows/notepad.exe"},{"title":"没有","meta":"m","link":null}],
            "collects":null,"egress":"标题","model":"小模型","tools":{"on":["get_me"],"offLine":null},"signed":"@me","signedIn":true,"canSignOut":true,"signInAgain":"重新登录","revoke":"去 GitHub 撤销。"}},
          {"id":"n","kind":"notifications","name":"系统通知","enabled":true}]}
        """;

    private static async Task<(FakeService, StewardStore)> Opened()
    {
        var service = new FakeService();
        service.Says(At, View);
        var store = new StewardStore(service.Store());
        await store.Load();
        return (service, store);
    }

    private static string Flow(string signed, string more = "") =>
        $$"""{"flow":"c1","source":null,"login":"oauth","signed":"{{signed}}","name":"GitHub","uses":"collect","want":{"text":"","default":"提到我的","note":"n"},"tools":[{"name":"get_me","readOnly":true,"on":true},{"name":"list","readOnly":true,"on":false},{"name":"write","readOnly":false,"on":false}]{{more}}}""";

    private static StewardConnect Open(StewardStore store, string preset)
    {
        new StewardConnect(store, store.View!.Presets.Single(p => p.Id == preset)).Show();
        return store.Connecting!;
    }

    [Fact]
    public void The_view_says_where_it_reads_and_what_can_be_added()
    {
        var view = new StewardView(Json.Parse(View));
        // What only macOS has is not offered, whatever a server says.
        Assert.Equal([SourceKind.Folder, SourceKind.Sessions], view.Parts[0].Items.Select(i => i.Kind));
        var (folder, sessions, account) = (view.Sources[0], view.Sources[1], view.Sources[2]);
        Assert.Equal(("每周", ("上次看过", true), null), (folder.Tidy?.Shown, folder.Tidying, folder.Account));
        Assert.Equal((2, 2, "读不了", null), (sessions.Folders.Count, sessions.Janus.Count, sessions.Problem?.Title, sessions.Tidy));
        var card = account.Account!;
        Assert.Equal((AccountState.NewTools, true, "受限", "标题 → 小模型"), (card.State, card.Alert, account.Problem?.Title, card.Egress));
        Assert.Equal("不用管 · 今天", Assert.Single(card.Today!.Value.Left).Line);
        // Only what a browser opens is a link.
        Assert.Equal(["https://github.com/a/b/pull/1", null, null], card.Recent.Select(r => r.Link?.AbsoluteUri));
        Assert.Equal([TidyChange.Trash, TidyChange.Mkdir, TidyChange.Move], view.Plans[0].Groups.SelectMany(g => g.Changes).Select(c => c.Kind));
    }

    [Fact]
    public void A_folder_is_picked_before_it_is_added_and_an_account_opens_its_sheet() => Run(async () =>
    {
        var (service, store) = await Opened();
        service.Says(At + "/sources", "{}");
        var parts = store.View!.Parts;
        await store.Add(parts[0].Items[0]);
        Assert.Empty(service.Sent);
        service.Effects.Folder = "/下载";
        await store.Add(parts[0].Items[0]);
        Assert.Equal(Json.Parse("""{"kind":"folder","path":"/下载"}"""), service.Sent[^1].Body);
        await store.Add(parts[1].Items[0]);
        Assert.Equal((ConnectStep.About, true, 1), (store.Connecting!.At, store.Connecting.Ready, service.Sent.Count));
    });

    [Fact]
    public void What_is_wanted_of_an_account_and_not_saved_stays() => Run(async () =>
    {
        var (service, store) = await Opened();
        Assert.Equal("提到我的", store.Want("g", "提到我的"));
        store.WriteWant("g", "提到我的", "提到我的，还有评审。");
        // 「以后收这类」 adds to the saved one, which is read anew: both stay.
        Assert.Equal("提到我的，还有评审。像「CI」也要收。", store.Want("g", "提到我的像「CI」也要收。"));
        Assert.Equal("提到我的，还有评审。像「CI」也要收。", store.Want("g", "提到我的像「CI」也要收。"));
        // Another text altogether leaves what they wrote.
        Assert.Equal("提到我的，还有评审。像「CI」也要收。", store.Want("g", "别处改的"));
        service.Says(At + "/sources/g", """{"message":"太长"}""", HttpStatusCode.BadRequest);
        await store.SaveWant("g");
        Assert.StartsWith("提到我的，还有评审", store.Want("g", "别处改的"), StringComparison.Ordinal);
        service.Says(At + "/sources/g", "{}");
        await store.SaveWant("g");
        Assert.Equal(Json.Parse("""{"want":"提到我的，还有评审。像「CI」也要收。"}"""), service.Sent[^1].Body);
        Assert.Equal("存下的", store.Want("g", "存下的"));
        store.WriteWant("g", "存下的", "改了");
        store.WriteWant("g", "存下的", "存下的");
        Assert.Equal("另一句", store.Want("g", "另一句"));
    });

    [Theory]
    [InlineData("提到我的，还有评审。")]
    // Shorter than what was saved: the end taken out does not come back.
    [InlineData("提到")]
    public void What_is_written_while_the_last_is_being_saved_is_there_once(string sent) => Run(async () =>
    {
        var (service, store) = await Opened();
        service.Says(At + "/sources/g", "{}");
        store.WriteWant("g", "提到我的", sent);
        var saving = store.SaveWant("g");
        // The box was drawn with what was saved before.
        Assert.Equal(sent, store.Want("g", "提到我的"));
        store.WriteWant("g", "提到我的", sent + "再加一句");
        Assert.Equal(sent + "再加一句", store.Want("g", "提到我的"));
        await saving;
        Assert.Equal(sent + "再加一句", store.Want("g", sent));
        await store.SaveWant("g");
        Assert.Equal(sent + "再加一句", service.Sent.Last(s => s.Path == At + "/sources/g").Body["want"].Str);

        // Not taken: both are there to save again.
        service.Says(At + "/sources/g", """{"message":"太长"}""", HttpStatusCode.BadRequest);
        store.WriteWant("g", "一", "一二");
        saving = store.SaveWant("g");
        store.WriteWant("g", "一", "一二三");
        await saving;
        Assert.Equal("一二三", store.Want("g", "一"));
        store.WriteWant("g", "一", "一");
        Assert.Equal("二", store.Want("g", "二"));
    });

    [Fact]
    public void Another_folder_of_records_goes_on_the_source_there_is_and_each_can_be_left_out() => Run(async () =>
    {
        var (service, store) = await Opened();
        var sessions = store.View!.Sources[1];
        service.Says(At + "/sources/s", "{}");
        service.Effects.Folder = "/c2";
        service.Says(At, View.Replace("""{"of":"codex",""", """{"of":"claude","path":"/c2/projects","agent":"Claude Code"},{"of":"codex",""", StringComparison.Ordinal));
        _ = store.Add(store.View.Parts[0].Items[1]);
        await Until(() => store.Fresh.Count > 0, "the new folder marked");
        Assert.Equal(Json.Parse("""{"records":[{"of":"claude","path":"/c"},{"of":"codex","path":"/x"},{"path":"/c2"}]}"""), service.Sent[^1].Body);
        Assert.Equal(("/c2/projects", true), (Assert.Single(store.Fresh), store.Unfolded.Contains("s")));
        await store.DropRecords(sessions, sessions.Folders[0]);
        Assert.Equal(Json.Parse("""{"records":[{"of":"codex","path":"/x"}]}"""), service.Sent[^1].Body);
        await store.ReadOwn(sessions, sessions.Janus[1], true);
        Assert.Equal(Json.Parse("""{"janus":["solos","runs"]}"""), service.Sent[^1].Body);
        await store.ReadOwn(sessions, sessions.Janus[0], false);
        Assert.Equal(Json.Parse("""{"janus":[]}"""), service.Sent[^1].Body);
    });

    [Fact]
    public void The_kept_conversations_are_found_and_deleted_once_the_person_says_so() => Run(async () =>
    {
        const string Page = """{"rows":[{"n":7,"title":"登录一直 401","sub":"Claude Code · shop"}],"next":31,"empty":null}""";
        var (service, store) = await Opened();
        Assert.Null(store.View!.Sources[0].Kept);
        Assert.Equal((2, "存了 2 个会话"), (store.View.Sources[1].Kept!.Count, store.View.Sources[1].Kept!.Line));
        service.Says(At + "/sessions", Page);
        await store.LoadKept();
        var kept = Assert.Single(store.Kept.Value!.Rows);
        Assert.Equal((7L, "登录一直 401", 31), (kept.N, kept.Title, store.Kept.Value.Next));
        // Not confirmed, nothing is sent.
        service.Effects.Yes = false;
        await store.DropKept(kept);
        Assert.Equal(0, service.Count("DELETE " + At + "/sessions/7"));
        service.Effects.Yes = true;
        service.Says(At + "/sessions/7", "{}");
        service.Says(At + "/sessions", """{"rows":[],"next":null,"empty":"还没有存下会话"}""");
        await store.DropKept(kept);
        Assert.Equal(1, service.Count("DELETE " + At + "/sessions/7"));
        Assert.Equal("还没有存下会话", store.Kept.Value!.Empty);
    });

    [Fact]
    public void Removing_and_signing_out_ask_first_and_say_where_to_take_the_permission_back() => Run(async () =>
    {
        var (service, store) = await Opened();
        var account = store.View!.Sources[2];
        await store.Remove(account);
        Assert.Contains("去 GitHub 撤销。", service.Effects.Asked!.Text, StringComparison.Ordinal);
        await store.SignOut(account);
        Assert.DoesNotContain(service.Asked, a => !a.StartsWith("GET", StringComparison.Ordinal));
        service.Effects.Yes = true;
        service.Says(At + "/sources/g", "{}");
        service.Says(At + "/sources/g/sign-out", "{}");
        await store.SignOut(account);
        await store.Remove(account);
        Assert.Equal(["POST /api/steward/sources/g/sign-out", "DELETE /api/steward/sources/g"], service.Asked.Where(a => !a.StartsWith("GET", StringComparison.Ordinal)));
    });

    [Fact]
    public void An_account_is_connected_step_by_step() => Run(async () =>
    {
        var (service, store) = await Opened();
        var c = Open(store, "github");
        service.Says(Connect, Flow("needed"));
        await c.Next();
        Assert.Equal((ConnectStep.Login, false, "提到我的", "GitHub", 0), (c.At, c.Ready, c.Want, c.Name, c.Tools.Count));
        service.Says(Connect + "/c1/login", """{"url":"http://127.0.0.1:9/authorize"}""");
        service.Says(Connect + "/c1", Flow("waiting"));
        await c.Login();
        Assert.Equal(("http://127.0.0.1:9/authorize", true), (Assert.Single(service.Effects.Opened).AbsoluteUri, c.Flow!.Waits));
        // Not signed in, it does not go on.
        await c.Next();
        Assert.Equal(ConnectStep.Login, c.At);
        // The browser came back: the stream says the steward changed.
        service.Says(Connect + "/c1", Flow("done"));
        await store.Heard([new StreamNotice.Thing(StreamNotice.Things.Steward)]);
        Assert.Equal((true, "get_me"), (c.Ready, Assert.Single(c.Tools)));
        await c.Next();
        c.Want = "只要提到我的";
        c.Use("list", true);
        // What the person wrote stays, whatever is read meanwhile.
        await c.Reload();
        Assert.Equal("只要提到我的", c.Want);
        service.Says(Connect + "/c1/preview", """{"message":"模型没回"}""", HttpStatusCode.BadGateway);
        await c.Next();
        Assert.Equal((ConnectStep.Preview, false, "模型没回"), (c.At, c.Ready, store.Root.Problems[^1].Problem.Title));
        service.Says(Connect + "/c1/preview", """{"line":"收进 2，跳过 3","samples":[{"title":"a","meta":"m"}],"skipped":[],"note":"n"}""");
        await c.Look();
        Assert.Equal((true, "收进 2，跳过 3", 0), (c.Ready, c.Preview!.Line, store.Root.Problems.Count));
        service.Says(Connect + "/c1/finish", "{}");
        await c.Next();
        Assert.Equal(Json.Parse("""{"name":"GitHub","want":"只要提到我的","tools":["get_me","list"]}"""), service.Sent[^1].Body);
        Assert.Equal((null, "GitHub 连上了"), (store.Root.Sheet, store.Root.Toast));
        // Saved, there is nothing to give up.
        Assert.DoesNotContain("DELETE /api/steward/connect/c1", service.Asked);
    });

    [Fact]
    public void A_sign_in_that_is_no_page_is_not_opened() => Run(async () =>
    {
        var (service, store) = await Opened();
        var c = Open(store, "github");
        service.Says(Connect, Flow("needed"));
        await c.Next();
        service.Says(Connect + "/c1", Flow("needed"));
        service.Says(Connect + "/c1/login", """{"url":"file:///C:/Windows/System32/calc.exe"}""");
        await c.Login();
        Assert.Empty(service.Effects.Opened);
        Assert.Equal("登录页的地址不是网页，没有打开", store.Root.Problems[^1].Problem.Title);
    });

    [Fact]
    public void The_app_password_is_kept_only_until_it_is_taken() => Run(async () =>
    {
        var (service, store) = await Opened();
        var c = Open(store, "gmail");
        service.Says(Connect, Flow("needed").Replace("oauth", "password", StringComparison.Ordinal));
        await c.Next();
        c.Address = "me@example.com";
        Assert.False(c.Ready);
        c.Password = "wrong";
        service.Says(Connect + "/c1", Flow("needed", ""","problem":{"title":"密码不对"}"""));
        await c.Next();
        Assert.Equal((ConnectStep.Password, "wrong", "密码不对"), (c.At, c.Password, c.Flow?.Problem?.Title));
        service.Says(Connect + "/c1", Flow("done"));
        await c.Next();
        Assert.Equal((ConnectStep.Want, ""), (c.At, c.Password));
        c.Password = c.Token = "x";
        store.Root.CloseSheet();
        Assert.Equal(("", ""), (c.Password, c.Token));
    });

    [Fact]
    public void Closed_before_it_is_saved_it_is_given_up_even_when_it_only_now_began() => Run(async () =>
    {
        var (service, store) = await Opened();
        service.Says(Connect, Flow("needed"));
        service.Says(Connect + "/c1", "{}");
        var c = Open(store, "github");
        await c.Next();
        store.Root.CloseSheet();
        await Until(() => service.Count("DELETE /api/steward/connect/c1") == 1, "the connection given up");

        c = Open(store, "github");
        var going = c.Next();
        store.Root.CloseSheet();
        await going;
        Assert.Equal((2, ConnectStep.About), (service.Count("DELETE /api/steward/connect/c1"), c.At));
        Assert.Null(store.Connecting);
    });

    [Fact]
    public void Another_address_is_another_server() => Run(async () =>
    {
        var (service, store) = await Opened();
        var c = Open(store, "custom");
        Assert.False(c.Ready);
        c.Url = " http://127.0.0.1:9/a ";
        service.Says(Connect, Flow("done").Replace("collect", "lookup", StringComparison.Ordinal));
        service.Says(Connect + "/c1", "{}");
        await c.Next();
        Assert.Equal(Json.Parse("""{"preset":"custom","url":"http://127.0.0.1:9/a"}"""), service.Sent[^1].Body);
        c.Back();
        // The same again is not begun again.
        await c.Next();
        Assert.Single(service.Sent);
        c.Back();
        (c.Pasting, c.Config) = (true, """{"url":"http://127.0.0.1:9/b"}""");
        service.Says(Connect, Flow("done", ""","x":1""").Replace("get_me", "find", StringComparison.Ordinal).Replace("c1", "c2", StringComparison.Ordinal));
        await c.Next();
        Assert.Equal((Json.Parse("""{"preset":"custom","config":"{\"url\":\"http://127.0.0.1:9/b\"}"}"""), "find"), (service.Sent[^1].Body, Assert.Single(c.Tools)));
        await Until(() => service.Count("DELETE /api/steward/connect/c1") == 1, "the first given up");
    });

    [Fact]
    public void An_account_connected_before_opens_where_it_is_changed() => Run(async () =>
    {
        var (service, store) = await Opened();
        service.Says(Connect, Flow("needed").Replace("\"source\":null", "\"source\":\"g\"", StringComparison.Ordinal));
        await store.ConnectAgain(store.View!.Sources[2], ConnectStep.Login);
        Assert.Equal((ConnectStep.Login, "g"), (store.Connecting!.At, store.Connecting.Flow!.Source));
        store.Root.CloseSheet();
        // Another sheet was opened while the other side was reached: it stays, and the connection is given up.
        service.Says(Connect, Flow("needed").Replace("\"c1\"", "\"c2\"", StringComparison.Ordinal));
        var asked = store.ConnectAgain(store.View.Sources[2], ConnectStep.Login);
        var writing = new SharedContextSheet("p", "写了一半");
        store.Root.Show(writing);
        await asked;
        Assert.Same(writing, store.Root.Sheet);
        Assert.Equal((1, "另一个窗口开着，没有打开「GitHub」。关掉后再点一次"), (service.Count("DELETE /api/steward/connect/c2"), store.Root.Toast));
        store.Root.CloseSheet();
        service.Says(Connect, """{"message":"没有这个信息源"}""", HttpStatusCode.BadRequest);
        await store.ConnectAgain(store.View.Sources[2], ConnectStep.Tools);
        Assert.Equal((null, "没打开"), (store.Connecting, store.Root.Problems[^1].Problem.Context));
    });

    [Fact]
    public void A_plan_runs_without_what_the_person_took_out() => Run(async () =>
    {
        var (service, store) = await Opened();
        var plan = store.View!.Plans[0];
        store.Look(plan);
        store.Keep("p", [1, 2], false);
        store.Keep("p", [1], true);
        Assert.Equal((StewardTab.Today, true, 2), (store.Tab, store.Planned.Contains("p"), Assert.Single(store.Without("p"))));
        var run = At + "/tidy-plans/p/run";
        service.Says(run, """{"message":"文件夹没有了"}""", HttpStatusCode.BadRequest);
        await store.Run(plan);
        // Not done: what was taken out stays out.
        Assert.Equal(("没收拾成", 1), (store.Root.Problems[^1].Problem.Context, store.Without("p").Count));
        service.Says(run, """{"line":"收拾好了 2 项","skipped":["旧.dmg：刚改过"]}""");
        await store.Run(plan);
        Assert.Equal(Json.Parse("""{"skip":[2]}"""), service.Sent[^1].Body);
        Assert.Equal(("收拾好了 2 项：旧.dmg：刚改过", 0, 0), (store.Root.Toast, store.Planned.Count, store.LeftOut.Count));
    });

    [Fact]
    public void A_problems_button_goes_to_the_sources() => Run(async () =>
    {
        var (_, store) = await Opened();
        await store.Root.Perform(new Problem.Target.Open("stewardSources", "g"), null);
        Assert.Equal((new Screen.Steward(), StewardTab.Sources), (store.Root.Screen, store.Root.StewardAt));
    });
}
