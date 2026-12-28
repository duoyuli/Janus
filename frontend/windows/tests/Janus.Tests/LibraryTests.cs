using System.Net;
using Janus.Base;
using Janus.State;
using static Janus.Tests.OneThread;

namespace Janus.Tests;

/// <summary>Settings › 资源库: what is in it, what comes into it, and the values that stay out of sight.</summary>
public sealed class LibraryTests
{
    private const string Library = """
        {"resources":[{"id":"s1","kind":"skill","name":"notes","description":"写发布说明","origin":{"type":"created"}},{"id":"s2","kind":"skill","name":"review","description":"审查","origin":{"type":"git"}},
                      {"id":"m1","kind":"mcp","name":"github","description":"代码托管"}],
         "skillGroups":[{"type":"source","source":"src","items":["s2","gone"]},{"type":"folder","path":"C:\\skills","items":[]},{"type":"created","items":["s1"]}],
         "sources":[{"id":"src","name":"acme/skills","updateAvailable":true,"pending":[{"path":"a","name":"a"},{"path":"b","name":"b"}]}],"autoUpdate":true}
        """;

    private static void With(Func<AppStore, LibraryStore, FakeService, Task> test) => Run(async () =>
    {
        var service = new FakeService();
        service.Says("/api/library", Library);
        service.Says("/api/library/recommended", """{"skills":[{"id":"r1"}],"servers":[]}""");
        var root = service.Store();
        var store = new LibraryStore(root);
        await store.Load();
        await test(root, store, service);
    });

    [Fact]
    public void Skills_are_listed_by_where_they_came_from() => With((root, store, _) =>
    {
        Assert.Equal([SkillGroup.Kind.Source, SkillGroup.Kind.Folder, SkillGroup.Kind.Created], store.Groups.Select(g => g.From));
        Assert.Equal(["src", @"C:\skills", ""], store.Groups.Select(g => g.Of));
        Assert.Equal("s2", Assert.Single(store.Groups[0].Skills)["id"].Str);
        Assert.Equal("m1", Assert.Single(store.Items(LibraryKind.Mcp))["id"].Str);
        Assert.Equal(("src", true, "r1"), (Assert.Single(store.Outdated), store.AutoUpdate, store.Recommended["skills"][0]["id"].Str));
        Assert.True(LibraryStore.Found(store.Items(LibraryKind.Skill)[0], "发布") && LibraryStore.Found(store.Items(LibraryKind.Skill)[0], "NOTES") && !LibraryStore.Found(store.Items(LibraryKind.Skill)[0], "审查"));
        root.LibraryKind = LibraryKind.Mcp;
        Assert.Equal("mcp", root.Services.Defaults.String("janus.libraryKind"));
        return Task.CompletedTask;
    });

    [Fact]
    public void Updating_on_its_own_says_whether_it_was_kept() => With(async (root, store, service) =>
    {
        service.Says("/api/library/settings", "{}");
        Assert.True(await store.SetAutoUpdate(false));
        service.Says("/api/library/settings", """{"message":"没存上"}""", HttpStatusCode.InternalServerError);
        Assert.False(await store.SetAutoUpdate(false));
        Assert.Equal("没存上", Assert.Single(root.Problems).Problem.Title);
    });

    [Fact]
    public void Each_source_says_what_its_update_changed_or_why_not() => With(async (root, store, service) =>
    {
        service.Says("/api/library/sources/src/update", """{"text":"更新了 2 个"}""");
        await store.Update(["src", "off"]);
        Assert.Equal("更新了 2 个\n更新失败：没有", root.Toast);
        Assert.Empty(store.Busy);
    });

    [Fact]
    public void A_link_is_looked_through_and_what_is_picked_comes_in() => With(async (root, store, service) =>
    {
        service.Says("/api/library/sources", """{"id":"src","offers":[{"path":"a"},{"path":"b"}]}""");
        service.Says("/api/library/sources/src/import", """[{"name":"b"}]""");
        store.Adding.Link = " https://github.com/acme/skills ";
        await store.Adding.Fetch();
        Assert.Equal(("https://github.com/acme/skills", "", "找到 2 个 Skill，选择要导入的"), (service.Sent[0].Body["url"].Str, store.Adding.Link, root.Toast));
        Assert.True(store.Adding.Choosing("src") && store.Adding.Picked("src", "a"));
        store.Adding.Pick("src", ["a"], on: false);
        await store.Adding.Import("src");
        Assert.Equal(["b"], service.Sent[^1].Body["paths"].Strings);
        Assert.Equal(("已导入 b", false), (root.Toast, store.Adding.Choosing("src")));
    });

    [Fact]
    public void A_link_that_fails_stays_to_be_corrected() => With(async (root, store, service) =>
    {
        service.Says("/api/library/sources", """{"message":"仓库不存在"}""", HttpStatusCode.BadRequest);
        store.Adding.Link = "https://github.com/acme/none";
        await store.Adding.Fetch();
        Assert.Equal(("https://github.com/acme/none", false, "仓库不存在"), (store.Adding.Link, store.Adding.Fetching, root.Problems[0].Problem.Title));
    });

    [Fact]
    public void A_folder_with_warnings_stays_listed_with_what_came_in() => With(async (_, store, service) =>
    {
        service.Says("/api/library/skills/scan", """{"path":"C:\\skills","offers":[{"path":"a"},{"path":"b"}],"imported":[]}""");
        service.Says("/api/library/skills/import", """{"imported":[{"path":"a","name":"a"}],"warnings":["b 读不出来"]}""");
        await store.Adding.Scan();
        Assert.Empty(service.Sent);
        service.Effects.Folder = @"C:\skills";
        await store.Adding.Scan();
        await store.Adding.ImportFolder();
        Assert.Equal(("a", "b 读不出来"), (store.Adding.Folder!["imported"][0]["path"].Str, store.Adding.Folder["warnings"][0].Str));
        service.Says("/api/library/skills/import", """{"imported":[],"warnings":[]}""");
        await store.Adding.ImportFolder();
        Assert.Null(store.Adding.Folder);
    });

    [Fact]
    public void Only_a_skill_written_in_janus_opens_to_change() => With(async (root, store, service) =>
    {
        service.Says("/api/library/resources/s1", """{"id":"s1","name":"notes","content":"写。"}""");
        service.Says("/api/library/resources/s2", """{"id":"s2","name":"review","content":"审。"}""");
        await store.OpenSkill(store.Items(LibraryKind.Skill)[1]);
        Assert.Equal("审。", Assert.IsType<SkillTextSheet>(root.Sheet).Text);
        await store.OpenSkill(store.Items(LibraryKind.Skill)[0]);
        var draft = Assert.IsType<SkillSheet>(root.Sheet).Draft;
        Assert.False(draft.Dirty);
        draft.Content = "改。";
        service.Says("/api/library/skills/s1", """{"name":"notes"}""");
        Assert.True(draft.Dirty && await store.SaveSkill(draft));
        Assert.Equal(1, service.Count("PUT /api/library/skills/s1"));
    });

    /// <summary>A conversation's own panel shows skills and servers too, with no page of the library open.</summary>
    [Fact]
    public void Elsewhere_a_skill_is_read_by_its_id_and_a_server_prepared_again() => Run(async () =>
    {
        var service = new FakeService();
        service.Says("/api/library/resources/s1", """{"id":"s1","name":"notes","content":"写。"}""");
        service.Says("/api/library/mcp/m1/warm", "{}");
        var root = service.Store();
        await root.ReadSkill("s1");
        Assert.Equal(("notes", "写。"), root.Sheet is SkillTextSheet { } sheet ? (sheet.Name, sheet.Text) : default);
        root.CloseSheet();
        await root.ReadSkill("gone");
        Assert.Null(root.Sheet);
        Assert.Single(root.Problems);
        var read = 0;
        await root.WarmMcp("m1", () => Task.FromResult(read++));
        Assert.Equal((1, 1), (read, service.Count("POST /api/library/mcp/m1/warm")));
    });

    [Theory]
    [InlineData("---\r\nname: a\r\n---\r\n# A", "```yaml\nname: a\n```\n# A")]
    [InlineData("---\n---\n# A", "```yaml\n\n```\n# A")]
    [InlineData("# A\n---\nb\n---\n", "# A\n---\nb\n---\n")]
    [InlineData("---\nname: a", "---\nname: a")]
    public void The_fields_of_a_skill_are_drawn_as_code(string text, string drawn) => Assert.Equal(drawn, new SkillTextSheet("a", text).Markdown);

    [Fact]
    public void Nothing_is_deleted_before_the_person_agrees() => With(async (_, store, service) =>
    {
        service.Says("/api/library/resources/m1", "{}");
        Assert.False(await store.Remove(store.Items(LibraryKind.Mcp)[0]));
        Assert.Equal("已经开始的不受影响。这个服务器会停下，填过的值一起删除。", service.Effects.Asked?.Text);
        Assert.Equal(0, service.Count("DELETE /api/library/resources/m1"));
        service.Effects.Yes = true;
        Assert.True(await store.Remove(store.Items(LibraryKind.Mcp)[0]));
    });

    // MARK: An MCP server's values

    private const string Saved = """
        {"line":"npx gh","json":"{\"env\":{\"TOKEN\":\"ghp-secret\"}}","draft":{"id":"m1","name":"github","transport":"stdio","command":"npx","args":["gh"],
         "vars":[{"name":"TOKEN","value":"ghp-secret"},{"name":"EMPTY","value":""},{"name":"OTHER","value":"other-secret"}]}}
        """;

    /// <summary>The service's draft endpoint as far as the editor needs it: what it is sent comes back, the body made of it.</summary>
    private static void Drafts(FakeService service) => service.Answers["/api/library/mcp/draft"] = request =>
    {
        var draft = Json.Parse(request.Content!.ReadAsStringAsync().GetAwaiter().GetResult())["draft"];
        return (HttpStatusCode.OK, Json.Of(("draft", draft), ("line", "npx gh"), ("json", $"{draft}"), ("several", Json.List([])), ("error", Json.Null), ("body", Json.Of(("name", draft["name"]), ("vars", draft["vars"])))).ToString());
    };

    private static void Editing(Func<AppStore, McpEditing, FakeService, Task> test) => With(async (root, store, service) =>
    {
        service.Says("/api/library/mcp/m1/draft", Saved);
        service.Says("/api/library/mcp/m1", """{"name":"github"}""");
        Drafts(service);
        await store.EditMcp(store.Items(LibraryKind.Mcp)[0]);
        await test(root, Assert.IsType<McpSheet>(root.Sheet).Editing, service);
    });

    private static Json Put(FakeService service) => service.Sent.Last(s => s.Path == "/api/library/mcp/m1").Body["vars"];

    [Fact]
    public void A_saved_value_is_not_in_what_the_editor_shows_and_is_saved_as_it_was() => Editing(async (_, editing, service) =>
    {
        Assert.Equal([("TOKEN", "", true), ("EMPTY", "", false), ("OTHER", "", true)], editing.Vars);
        await editing.Show(McpEditing.View.Json);
        Assert.Contains("TOKEN", editing.Text, StringComparison.Ordinal);
        Assert.DoesNotContain("secret", editing.Text + editing.Draft, StringComparison.Ordinal);
        Assert.False(editing.Dirty);
        Assert.True(await editing.Save());
        Assert.Equal(["ghp-secret", "", "other-secret"], Put(service).Array.Select(v => v["value"].Str));
        // Nor did it go anywhere but where it is saved.
        Assert.DoesNotContain(service.Sent, s => s.Path.EndsWith("/draft", StringComparison.Ordinal) && $"{s.Body}".Contains("secret", StringComparison.Ordinal));
    });

    [Fact]
    public void A_value_written_replaces_the_saved_one_and_another_name_keeps_it() => Editing(async (_, editing, service) =>
    {
        var dots = editing.Dots(0);
        editing.WriteVar(0, "new", dots);
        Assert.Equal(("TOKEN", "new", false), editing.Vars[0]);
        editing.WriteVar(0, "", dots);
        Assert.Equal(("TOKEN", "", true), editing.Vars[0]);
        editing.WriteVar(0, "new", dots);
        editing.NameVar(2, "RENAMED");
        editing.RemoveVar(1);
        editing.AddVar();
        editing.NameVar(2, "ADDED");
        editing.WriteVar(2, "x", null);
        Assert.True(editing.Dirty && await editing.Save());
        Assert.Equal([("TOKEN", "new"), ("RENAMED", "other-secret"), ("ADDED", "x")], Put(service).Array.Select(v => (v["name"].Str, v["value"].Str)));
    });

    [Fact]
    public void What_was_typed_last_is_saved_and_bad_json_is_not() => Editing(async (_, editing, service) =>
    {
        service.Says("/api/library/mcp/draft", """{"draft":{"command":"uvx","args":["x"]}}""");
        editing.TypeLine("uvx x");
        Drafts(service);
        service.Says("/api/library/mcp/draft", """{"draft":{"command":"uvx","args":["x"]},"body":{"command":"uvx","vars":[]}}""");
        Assert.True(await editing.Save());
        Assert.Equal("uvx", editing.Draft["command"].Str);

        await editing.Show(McpEditing.View.Json);
        service.Says("/api/library/mcp/draft", """{"error":"这不是 MCP 服务器的 JSON","several":[]}""");
        editing.TypeText("{");
        Assert.False(await editing.Save());
        Assert.Equal(1, service.Count("PUT /api/library/mcp/m1"));
        await editing.Show(McpEditing.View.Form);
        Assert.Equal((McpEditing.View.Json, "这不是 MCP 服务器的 JSON"), (editing.Shown, editing.Bad));
    });

    [Fact]
    public void Json_with_several_servers_adds_them_all() => With(async (root, store, service) =>
    {
        service.Says("/api/library/mcp/draft", """{"line":"","draft":{"id":"","vars":[]}}""");
        await store.EditMcp(null);
        var editing = Assert.IsType<McpSheet>(root.Sheet).Editing;
        Assert.False(editing.Dirty);
        service.Says("/api/library/mcp/draft", """{"json":"{}","draft":{"id":"","vars":[]}}""");
        await editing.Show(McpEditing.View.Json);
        service.Says("/api/library/mcp/draft", """{"several":["a","b"],"draft":{"id":"","vars":[]}}""");
        editing.TypeText("两个");
        await Until(() => editing.Several.Count == 2, "both read");
        await editing.Show(McpEditing.View.Form);
        Assert.Equal((McpEditing.View.Json, "这里有多个服务器，表单一次只能编辑一个"), (editing.Shown, editing.Bad));
        editing.TypeText("两个");
        service.Says("/api/library/mcp/import", """{"resources":[{"name":"a"}],"warnings":["b 连不上"]}""");
        await Until(() => editing.Bad.Length == 0, "read again");
        Assert.True(await editing.Save());
        Assert.Equal("已添加 a；跳过：b 连不上", root.Toast);
    });

    [Fact]
    public void A_recommended_server_that_needs_a_key_opens_its_editor() => With(async (root, store, service) =>
    {
        service.Says("/api/library/recommended/add", """{"editor":{"note":"填上 Token","line":"npx x","draft":{"id":"","name":"x","vars":[{"name":"TOKEN","value":""}]}}}""");
        await store.AddRecommended(LibraryKind.Mcp, "x");
        var editing = Assert.IsType<McpSheet>(root.Sheet).Editing;
        Assert.Equal(("填上 Token", "x", false), (editing.Note, editing.Draft["name"].Str, editing.Vars[0].Kept));
    });
}
