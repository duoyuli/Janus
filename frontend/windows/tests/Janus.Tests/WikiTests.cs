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
        {"name":"小管","wiki":{"path":"C:\\wiki","me":{"name":"我","title":"我"},
          "groups":[{"kind":"person","label":"人","count":3,"top":[{"name":"人/张三","title":"张三","unseen":true}],"rest":[{"name":"人/Lee","title":"Lee","private":true},{"name":"人/李四","title":"李四"}],"more":"还有 2 个"}],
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
        string[] Titles(string query, bool unfolded = false) => [.. people.Listed(query, unfolded).Select(r => r.Title)];
        Assert.Equal(["张三"], Titles(""));
        Assert.Equal(["张三", "Lee", "李四"], Titles(" ", unfolded: true));
        Assert.Equal(["Lee"], Titles(" lee "));
        Assert.Empty(Titles("王五"));
        Assert.Equal((("现在归纳", true), true, "我"), (wiki.Organize, people.Listed("", false)[0].Unseen, wiki.Me?.Title));
        Assert.Null(new StewardView(Json.Parse("{}")).Wiki.Organize);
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
}
