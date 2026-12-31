using System.Net;
using Janus.Base;
using Janus.State;
using Janus.Wire;
using static Janus.Tests.OneThread;

namespace Janus.Tests;

/// <summary>The steward's wiki: what is listed, the page that is open, and what the person does to pages.</summary>
public sealed class WikiTests
{
    private const string At = "/api/steward/wiki/page";

    private const string List = """
        {"name":"小管","wiki":{"me":{"name":"我","title":"我"},
          "groups":[{"kind":"person","label":"人","count":3,"fresh":"1 新","top":[{"name":"人/张三","title":"张三","unseen":true}],"rest":[{"name":"人/Lee","title":"Lee","private":true},{"name":"人/李四","title":"李四"}],"more":"还有 2 个"}],
          "status":{"line":"今天归纳过","action":"现在归纳","busy":true,"failure":null},"empty":null,
          "suggestions":[{"id":"g1","page":"人/张三","line":"改写你写的一条"}],"kinds":[{"kind":"person","label":"人"}]},
         "messages":[{"id":"r","kind":"reply","text":"好","pages":{"line":"参考了","help":"","pages":[{"page":"人/张三","title":"张三"}]}}],
         "followUps":{"open":[{"id":"f","text":"约他","state":"open","page":"张三","project":{"id":"p","name":"官网"}}]}}
        """;

    private const string Page = """
        {"name":"人/张三","title":"张三","meta":"你改过 · 今天","aliases":["老张"],"path":"C:\\wiki\\人\\张三.md","text":"# 张三\n","summary":"设计师","summaryParts":[{"text":"设计师"}],"summaryMine":true,
         "sections":[{"heading":"工作","items":[{"id":"i1","parts":[{"text":"和"},{"text":"李四","page":"人/李四"}],"mine":false,"refs":[{"n":1,"quote":"原话","title":"例会","source":"笔记","at":"昨天"}]}],"notes":["随手写的"]}],
         "backlinks":[{"name":"我","title":"我"}],"followUps":[{"id":"f","text":"约他","due":"明天"}],"history":[{"commit":"c1","line":"改了","who":"你","at":"今天","canUndo":true}],"suggestions":[],"note":"标着你的","tidy":null}
        """;

    private static async Task<(FakeService Service, StewardStore Steward)> Opened()
    {
        var service = new FakeService();
        service.Says("/api/steward", List);
        service.Says(At, Page);
        var steward = new StewardStore(service.Store());
        await steward.Load();
        return (service, steward);
    }

    [Fact]
    public void The_first_few_of_a_kind_are_listed_and_what_is_looked_for_is_found_past_them()
    {
        var wiki = new StewardView(Json.Parse(List)).Wiki;
        var people = Assert.Single(wiki.Groups);
        string[] Titles(string query, bool folded = false, bool whole = false, string? open = null) => [.. people.Listed(query, folded, whole, open).Select(r => r.Title)];
        Assert.Equal(["张三"], Titles(""));
        Assert.Equal(["张三", "Lee", "李四"], Titles(" ", whole: true));
        Assert.Empty(Titles("", folded: true, whole: true));
        // The page that is open is always among them, wherever it is.
        Assert.Equal(["张三", "李四"], Titles("", open: "人/李四"));
        Assert.Equal(["李四"], Titles("", folded: true, open: "人/李四"));
        Assert.Equal(["张三"], Titles("", folded: true, open: "人/张三"));
        Assert.Equal(["Lee"], Titles("lee", folded: true, open: "人/李四"));
        Assert.Equal(["张三", "Lee", "李四"], Titles("", whole: true, open: "人/李四"));
        Assert.Equal(["Lee"], Titles(" lee "));
        Assert.Empty(Titles("王五"));
        Assert.Equal((("现在归纳", true), true, "我"), (wiki.Organize, people.Listed("")[0].Unseen, wiki.Me?.Title));
        Assert.Equal("1 新", people.Fresh);
        Assert.Null(new StewardView(Json.Parse("{}")).Wiki.Organize);
    }

    /// <summary>A page past the first five that is open is listed already: 「还有 N 个」 does not count it, and with no other there is nothing to ask for.</summary>
    [Theory]
    [InlineData(5, null, 0)]
    [InlineData(6, null, 1)]
    [InlineData(6, 6, 0)]
    [InlineData(7, 7, 1)]
    [InlineData(7, 1, 2)]
    public void What_is_left_does_not_count_the_page_that_is_open(int pages, int? open, int left)
    {
        Json Rows(IEnumerable<int> of) => Json.List(of.Select(n => Json.Of(("name", $"人/{n}"), ("title", $"{n}"))));
        var group = new WikiGroup(Json.Of(("kind", "person"), ("top", Rows(Enumerable.Range(1, 5))), ("rest", Rows(Enumerable.Range(6, pages - 5)))));
        var name = open is { } n ? $"人/{n}" : null;
        Assert.Equal(left, group.Left(name));
        Assert.Equal(left, group.Listed("", whole: true).Count - group.Listed("", open: name).Count);
    }

    [Fact]
    public void The_journal_starts_folded_and_what_the_person_folds_is_kept()
    {
        var (service, defaults) = (new FakeService(), new Defaults());
        WikiStore Opened() => new StewardStore(service.Store(defaults)).Wiki;
        var wiki = Opened();
        Assert.Equal(["journal"], wiki.Folded);
        wiki.Fold("person");
        Assert.Equal(["journal", "person"], Opened().Folded);
        wiki.Fold("person");
        wiki.Fold("journal");
        // None folded is kept too, and is not the first time again.
        Assert.Empty(Opened().Folded);
    }

    [Fact]
    public void Where_a_page_is_named_it_can_be_opened()
    {
        var view = new StewardView(Json.Parse(List));
        Assert.Equal(new WikiLink("人/张三", "张三"), Assert.Single(view.Messages[0].Pages!.Value.Of));
        var f = view.FollowUps.Open.Single();
        Assert.Equal(("张三", "官网"), (f.Page, string.Join("", f.About)));
    }

    [Fact]
    public void A_page_says_who_wrote_what_and_what_it_rests_on()
    {
        var page = new WikiPage(Json.Parse(Page));
        var item = page.Sections[0].Items[0];
        Assert.Equal(("你改过 · 今天 · 老张", true, false), (page.Facts, page.Summary?.Mine, item.Mine));
        Assert.Equal([null, "人/李四"], item.Words.Select(w => w.Page));
        Assert.Equal(new WikiRef(1, "例会", "原话", "笔记 · 昨天"), item.Refs[0]);
    }

    [Fact]
    public void A_page_opened_by_its_title_is_the_one_in_its_folder() => Run(async () =>
    {
        var (_, steward) = await Opened();
        await steward.Wiki.Open("张三");
        Assert.Equal((StewardTab.Wiki, "人/张三", "张三"), (steward.Tab, steward.Wiki.Name, steward.Wiki.Page?.Title));
    });

    [Fact]
    public void One_that_is_gone_closes_and_says_so_only_when_it_was_asked_for() => Run(async () =>
    {
        var (service, steward) = await Opened();
        var wiki = steward.Wiki;
        await wiki.Open("人/张三");
        service.Says(At, """{"message":"没有「人/张三」这一页"}""", HttpStatusCode.NotFound);
        await wiki.ReadAll();
        Assert.Equal((null, null, null), (wiki.Name, wiki.Page, steward.Root.Toast));
        await wiki.Open("人/张三");
        Assert.Equal((null, "没有「人/张三」这一页"), (wiki.Name, steward.Root.Toast));
        service.Says(At, """{"message":"读不了"}""", HttpStatusCode.InternalServerError);
        await wiki.Open("人/张三");
        Assert.IsType<Loadable<WikiPage>.Failed>(wiki.Read);
    });

    [Fact]
    public void A_page_is_saved_over_what_it_was_begun_from() => Run(async () =>
    {
        var (service, steward) = await Opened();
        await steward.Wiki.Open("人/张三");
        var began = steward.Wiki.Page!;
        // Another editor wrote meanwhile, and the page was read again.
        service.Says(At, Page.Replace("# 张三\\n", "# 张三\\n别处写的\\n", StringComparison.Ordinal));
        await steward.Wiki.ReadAll();
        Assert.True(await steward.Wiki.Save(began, "# 张三\n我写的\n"));
        var sent = service.Sent.Last(s => s.Item1 == At).Item2;
        Assert.Equal(("人/张三", "# 张三\n", "# 张三\n我写的\n"), (sent["name"].Str, sent["base"].Str, sent["text"].Str));
        service.Says(At, """{"message":"这一页在你编辑时又改过了"}""", HttpStatusCode.BadRequest);
        Assert.False(await steward.Wiki.Save(began, "# 张三\n我写的\n"));
        Assert.Contains(steward.Root.Problems, p => p.Problem.Context == "没存上");
    });

    [Fact]
    public void A_new_page_opens_where_the_server_put_it() => Run(async () =>
    {
        var (service, steward) = await Opened();
        Assert.True(await steward.Wiki.Create(" 张三 ", "person"));
        Assert.Equal("人/张三", steward.Wiki.Name);
        Assert.Equal(("张三", "person"), (service.Sent[^1].Item2["name"].Str, service.Sent[^1].Item2["kind"].Str));
        service.Says(At, """{"message":"已经有这一页"}""", HttpStatusCode.BadRequest);
        Assert.False(await steward.Wiki.Create("张三", "person"));
    });

    [Fact]
    public void Deleting_asks_first_and_undoing_names_the_change() => Run(async () =>
    {
        var (service, steward) = await Opened();
        var wiki = steward.Wiki;
        await wiki.Open("人/张三");
        var page = wiki.Page!;
        service.Says(At + "/restore", """{"ok":true}""");
        await wiki.Undo(page, page.History[0]);
        Assert.Equal(("c1", "已撤销"), (service.Sent[^1].Item2["commit"].Str, steward.Root.Toast));
        await wiki.Delete(page);
        Assert.Equal((0, "人/张三"), (service.Count("DELETE " + At), wiki.Name));
        service.Effects.Yes = true;
        await wiki.Delete(page);
        Assert.Equal((1, null), (service.Count("DELETE " + At), wiki.Name));
    });

    [Fact]
    public void Obsidian_is_given_the_file_or_the_person_told_how_to_get_it() => Run(async () =>
    {
        var (service, steward) = await Opened();
        await steward.Wiki.Open("人/张三");
        steward.Wiki.Obsidian(steward.Wiki.Page!);
        Assert.StartsWith("没找到 Obsidian", steward.Root.Toast, StringComparison.Ordinal);
        service.Effects.HasObsidian = true;
        steward.Wiki.Obsidian(steward.Wiki.Page!);
        var at = Assert.Single(service.Effects.Opened).OriginalString;
        Assert.Equal(@"C:\wiki\人\张三.md", Uri.UnescapeDataString(at["obsidian://open?path=".Length..]));
        Assert.DoesNotContain('\\', at);
    });

    private const string Off = """{"connected":false,"line":"Wiki 只在这台电脑上","action":"同步到 Git 仓库…","note":"填一个","placeholder":"git@h:x.git","test":"测试并连接"}""";

    private static string With(string remote) => List.Replace("\"wiki\":{", $"\"wiki\":{{\"remote\":{remote},", StringComparison.Ordinal);

    [Fact]
    public void How_the_sync_goes_is_the_servers_to_say()
    {
        WikiRemote? Of(string remote) => new StewardView(Json.Parse(With(remote))).Wiki.Remote;
        Assert.Null(new StewardView(Json.Parse(List)).Wiki.Remote);
        Assert.Equal((false, "同步到 Git 仓库…", "测试并连接", null), (Of(Off)!.Connected, Of(Off)!.Connect, Of(Off)!.Test, Of(Off)!.Ask));
        var asks = Of("""{"connected":true,"line":"要你决定","detail":"你选之前先不同步。","ask":{"line":"以哪边为准？","choices":[{"choice":"theirs","label":"仓库"},{"choice":"ours","label":"这台电脑"}]},"tidy":["「张三」在两边都改了"],"problem":null}""")!;
        Assert.Equal(["theirs", "ours"], asks.Ask!.Choices.Select(c => c.Choice));
        Assert.Equal(("「张三」在两边都改了", null), (Assert.Single(asks.Tidy), asks.Problem));
        Assert.Equal("没能登录", Of("""{"connected":true,"problem":{"title":"没能登录","owner":"user"}}""")!.Problem?.Title);
    }

    [Fact]
    public void An_address_is_kept_with_how_its_test_went_until_it_passes() => Run(async () =>
    {
        const string Remote = "/api/steward/wiki/remote";
        var (service, steward) = await Opened();
        var wiki = steward.Wiki;
        await wiki.Connect();
        wiki.Address = new() { Url = "  " };
        await wiki.Connect();
        Assert.Equal((0, 0), (service.Count("POST " + Remote), service.Effects.InFront));

        var address = wiki.Address = new() { Url = " git@h:x.git " };
        service.Says(Remote, """{"connected":false,"checks":[{"line":"地址","tone":"green"},{"line":"能连上、能读","tone":"red","detail":"没登录"}]}""");
        await wiki.Connect();
        Assert.Equal("git@h:x.git", service.Sent[^1].Body["url"].Str);
        Assert.Equal([new("地址", "", Tone.Green), new("能连上、能读", "没登录", Tone.Red)], wiki.Address!.Checks);
        // A window Git signs in with may come in front of the app's.
        Assert.Equal((1, false, true), (service.Effects.InFront, address.Testing, address.Ready));

        service.Says(Remote, """{"message":"坏了"}""", HttpStatusCode.InternalServerError);
        await wiki.Connect();
        Assert.Equal((2, "没测成"), (wiki.Address!.Checks.Count, steward.Root.Problems[^1].Problem.Context));
        service.Says(Remote, """{"connected":true,"checks":[]}""");
        await wiki.Connect();
        Assert.Null(wiki.Address);
    });

    [Fact]
    public void Disconnecting_asks_first_and_an_answer_is_sent_as_chosen() => Run(async () =>
    {
        const string Remote = "/api/steward/wiki/remote";
        var (service, steward) = await Opened();
        service.Says(Remote, """{"ok":true}""");
        service.Says(Remote + "/sync", """{"ok":true}""");
        service.Says(Remote + "/answer", """{"ok":true}""");
        var remote = new WikiRemote(Json.Parse("""{"connected":true,"disconnect":"断开","disconnectNote":"仓库里的不动。"}"""));
        await steward.Wiki.Answer("ours");
        Assert.Equal((Remote + "/answer", "ours"), (service.Sent[^1].Path, service.Sent[^1].Body["choice"].Str));
        await steward.Wiki.Sync();
        Assert.Equal((1, 1), (service.Count($"POST {Remote}/sync"), service.Effects.InFront));
        await steward.Wiki.Disconnect(remote);
        Assert.Equal(("仓库里的不动。", 0), (service.Effects.Asked?.Text, service.Count("DELETE " + Remote)));
        service.Effects.Yes = true;
        await steward.Wiki.Disconnect(remote);
        Assert.Equal(1, service.Count("DELETE " + Remote));
    });
}
