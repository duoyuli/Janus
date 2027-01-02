using System.Net;
using Janus.Base;
using Janus.State;
using static Janus.Tests.OneThread;

namespace Janus.Tests;

/// <summary>Settings › 团队: who is listed, and what is changed of one.</summary>
public sealed class EmployeesTests
{
    private const string Lin = """{"id":"lin","name":"林舟","duty":"写代码","agent":"claude","model":"big","effort":"high","session":{},"group":"研发","avatar":"h1","usage":{"idle":false},"presets":[{"id":"duo","name":"两人组"}]}""";
    private const string Han = """{"id":"han","name":"韩松","duty":"审代码","agent":"claude","group":"","spare":true,"usage":{"idle":true}}""";
    private const string Old = """{"id":"old","name":"旧人","duty":"写代码","archived":true}""";

    private static string Setup(string lin = Lin, string rest = $"{Han},{Old}") => $$"""
        {"agents":[{"id":"off","phase":"failed"},{"id":"pi","phase":"ok"},{"id":"claude","name":"Claude Code","phase":"ok","options":{} }],"defaultWho":{"agent":"claude"},"employees":[{{lin}},{{rest}}],
         "employeeGroups":[{"group":"研发","employees":["lin"]},{"group":"","employees":["han"]}],
         "presets":[{"id":"duo","name":"两人组","lead":{"employee":"lin"},"seats":[{"employee":"lin"},{"employee":"han"}],"deleteNote":"两个项目会改用别人。"} ] }
        """;

    private static void With(Func<AppStore, EmployeesStore, FakeService, Task> test) => Run(async () =>
    {
        var service = new FakeService();
        service.Says("/api/setup", Setup());
        var root = service.Store();
        var store = new EmployeesStore(root) { Rest = TimeSpan.FromMilliseconds(5) };
        await root.LoadSetup();
        await test(root, store, service);
    });

    private static EmployeeEdit Edit(AppStore root, EmployeesStore store, string id = "lin") => store.Edit(root.Employee(id)!);

    [Fact]
    public void The_list_goes_by_group_and_the_archived_come_last() => With((root, store, _) =>
    {
        IEnumerable<string> Listed() => store.Sections.SelectMany(s => s.Employees).Select(e => e.Id);
        Assert.Equal(["研发", ""], store.Sections.Select(s => s.Group));
        Assert.Equal(["lin", "han"], Listed());
        Assert.Equal(["old"], store.Archived.Select(e => e.Id));
        store.Query = " 写 ";
        Assert.Equal(["lin"], Listed());
        Assert.Equal(["old"], store.Archived.Select(e => e.Id));
        (store.Query, store.Of) = ("", EmployeesStore.Part.Idle);
        Assert.Equal(["han"], Listed());
        Assert.Empty(store.Archived);
        store.Of = EmployeesStore.Part.Spare;
        Assert.Equal(["han"], Listed());
        Assert.Equal("lin", store.Shown?.Id);
        root.SettingsEmployee = "old";
        Assert.Equal("old", store.Shown?.Id);
        root.SettingsEmployee = "gone";
        Assert.Equal("lin", store.Shown?.Id);
        return Task.CompletedTask;
    });

    [Fact]
    public void What_was_written_stays_when_the_record_is_read_again() => With(async (root, store, service) =>
    {
        var edit = Edit(root, store);
        edit.Put("name", "小林");
        Assert.True(store.Unsaved("lin"));
        service.Says("/api/setup", Setup(Lin.Replace("写代码", "写后端", StringComparison.Ordinal)));
        await root.LoadSetup();
        Assert.Equal(("小林", "写后端"), (edit.Name, edit.Draft["duty"].Str));
        Assert.True(edit.Dirty);
        edit.Settle();
        Assert.Equal(("林舟", false), (edit.Name, edit.Dirty));
        // Deleted by someone else: nothing is kept for them.
        edit.Put("name", "小林");
        service.Says("/api/setup", Setup(Han, Old));
        await root.LoadSetup();
        Assert.False(store.Unsaved("lin"));
    });

    [Fact]
    public void Another_agent_or_model_lets_go_of_what_it_does_not_have() => With((root, store, _) =>
    {
        var edit = Edit(root, store);
        edit.Choose(Json.Parse("""{"id":"mode","default":"ask"}"""), "auto");
        Assert.Equal("""{"mode":"auto"}""", $"{edit.Draft["session"]}");
        edit.Choose(Json.Parse("""{"id":"mode","default":"ask"}"""), "ask");
        Assert.False(edit.Dirty);
        var efforts = Json.Parse("""{"big":{"options":[{"value":"high"}]},"small":{"options":[{"value":"low"}]}}""");
        edit.Pick("big", efforts);
        Assert.Equal("high", edit.Draft["effort"].Str);
        edit.Pick("small", efforts);
        Assert.Equal(("small", ""), (edit.Draft["model"].Str, edit.Draft["effort"].Str));
        edit.Bind("claude");
        Assert.Equal("small", edit.Draft["model"].Str);
        edit.Bind("codex");
        Assert.Equal(("codex", ""), (edit.Draft["agent"].Str, edit.Draft["model"].Str));
        return Task.CompletedTask;
    });

    [Fact]
    public void The_server_is_asked_about_a_draft_once_it_rests() => With(async (root, store, service) =>
    {
        service.Says("/api/employees/draft", """{"canLead":true}""");
        var edit = Edit(root, store);
        edit.Put("duty", "写");
        var first = store.Judge(edit);
        edit.Put("duty", "写前端");
        await Task.WhenAll(first, store.Judge(edit));
        Assert.True(edit.Judged["canLead"].Truthy);
        Assert.Equal("写前端", Assert.Single(service.Sent).Body["duty"].Str);
        // What it does not depend on asks nothing again.
        edit.Put("name", "小林");
        await store.Judge(edit);
        Assert.Equal(1, service.Count("POST /api/employees/draft"));
    });

    [Fact]
    public void Saved_the_form_is_the_record_and_a_picture_that_failed_stays() => With(async (root, store, service) =>
    {
        var edit = Edit(root, store);
        edit.Put("name", "小林");
        edit.Picture = [1, 2, 3];
        var saved = Lin.Replace("林舟", "小林", StringComparison.Ordinal);
        service.Says("/api/setup/employees", saved);
        service.Says("/api/setup", Setup(saved));
        service.Says("/api/employees/lin/avatar", """{"message":"不是图片"}""", HttpStatusCode.BadRequest);
        Assert.Null(await store.Save(edit));
        Assert.Equal((false, true, "不是图片"), (edit.Saving, edit.Dirty, root.Problems[0].Problem.Title));
        Assert.Equal(edit.Original, edit.Draft);
        service.Says("/api/employees/lin/avatar", "{}");
        Assert.Equal("lin", await store.Save(edit));
        Assert.False(edit.Dirty);
        Assert.Equal("AQID", service.Sent.Last(s => s.Path.EndsWith("/avatar", StringComparison.Ordinal)).Body["data"].Str);
        Assert.Equal("已保存数字员工小林", root.Toast);
    });

    [Fact]
    public void A_refused_save_keeps_what_was_written() => With(async (root, store, service) =>
    {
        service.Says("/api/setup/employees", """{"message":"名字不能重复"}""", HttpStatusCode.BadRequest);
        var edit = Edit(root, store);
        edit.Put("name", "韩松");
        Assert.Null(await store.Save(edit));
        Assert.Equal(("韩松", true, false), (edit.Name, edit.Dirty, edit.Saving));
    });

    [Fact]
    public void One_in_use_is_not_asked_about_and_one_deleted_gives_way_to_the_next() => With(async (root, store, service) =>
    {
        service.Says("/api/setup", Setup(Lin[..^1] + ""","inUse":{"title":"林舟还在「两人组」里","fix":"先换人"}}"""));
        await store.Remove("lin");
        Assert.Equal("林舟还在「两人组」里", root.Problems[0].Problem.Title);
        Assert.Null(service.Effects.Asked);

        service.Says("/api/setup", Setup());
        await store.Remove("lin");
        Assert.Equal("删除「林舟」？", service.Effects.Asked?.Title);
        Assert.Equal(0, service.Count("DELETE /api/setup/employees/lin"));

        service.Effects.Yes = true;
        service.Says("/api/setup/employees/lin", "{}");
        await store.Remove("lin");
        Assert.Equal(1, service.Count("DELETE /api/setup/employees/lin"));
        Assert.Equal("han", root.SettingsEmployee);
    });

    [Fact]
    public void A_version_is_put_back_only_once_the_unsaved_may_go() => With(async (root, store, service) =>
    {
        service.Says("/api/employees/lin/history", """{"versions":[{"version":2,"title":"第 2 版","current":true},{"version":1,"title":"第 1 版"}]}""");
        service.Says("/api/employees/lin/history/1", """{"version":1,"current":false}""");
        service.Says("/api/employees/lin/history/1/restore", "{}");
        await store.OpenHistory("lin");
        var history = store.History!;
        Assert.Equal("第 2 版", history.Now);
        store.ShowHistory(history, shown: true);
        store.OpenVersion(history, 1);
        Assert.Null(history.Restorable);
        await Until(() => history.Revision.Value is not null, "the version");
        Assert.Equal(1, history.Restorable);

        Edit(root, store).Put("name", "小林");
        await store.Restore(history, 1);
        Assert.Equal(0, service.Count("POST /api/employees/lin/history/1/restore"));
        service.Effects.Yes = true;
        await store.Restore(history, 1);
        Assert.Equal((1, false, false), (service.Count("POST /api/employees/lin/history/1/restore"), history.Showing, store.Unsaved("lin")));
    });

    [Fact]
    public void The_versions_are_read_again_when_the_record_changed() => With(async (root, store, service) =>
    {
        service.Says("/api/employees/lin/history", """{"versions":[]}""");
        await store.OpenHistory("lin");
        await root.LoadSetup();
        Assert.Equal(1, service.Count("GET /api/employees/lin/history"));
        service.Says("/api/setup", Setup(Lin.Replace("写代码", "写后端", StringComparison.Ordinal)));
        await root.LoadSetup();
        await Until(() => service.Count("GET /api/employees/lin/history") == 2, "the versions read again");
    });

    [Fact]
    public void A_group_is_written_to_files_with_the_pictures() => With(async (root, store, service) =>
    {
        using var scratch = new Scratch();
        service.Effects.Folder = scratch.Path;
        service.Says("/api/employees/lin/file", "# 林舟");
        service.Says("/api/employees/lin/avatar", "png");
        await store.ExportGroup("研发");
        var folder = Path.Combine(scratch.Path, "研发");
        Assert.Equal(("# 林舟", "png"), (File.ReadAllText(Path.Combine(folder, "lin.md")), File.ReadAllText(Path.Combine(folder, "lin.png"))));
        Assert.Equal(folder, service.Effects.Revealed);
        service.Answers.Remove("/api/employees/han/file");
        await store.Export(root.Employee("han")!);
        Assert.Equal("导出失败", root.Problems[0].Problem.Context);
    });

    [Theory]
    [InlineData("研发", "研发")]
    [InlineData("a/b:c", "a_b_c")]
    [InlineData("..", "_")]
    [InlineData("con", "_con")]
    [InlineData("Nul.txt", "_Nul.txt")]
    [InlineData("组. ", "组")]
    public void A_group_with_a_name_no_folder_may_have_gets_one(string name, string folder) => Assert.Equal(folder, FileNames.Safe(name));

    [Fact]
    public void A_merge_says_all_it_changes_before_it_is_made() => With(async (root, store, service) =>
    {
        service.Says("/api/employees/tidy", """{"suggestions":[]}""");
        service.Says("/api/employees/tidy/3", """{"text":"并好了"}""");
        var merge = Json.Parse("""{"n":3,"action":"合并","merge":{"from":[{"id":"han","name":"韩松"}],"into":{"id":"lin","name":"林舟"},"duty":"写和审代码"},"confirm":{"title":"把韩松并进林舟？","text":"韩松归档。"}}""");
        await store.AcceptTidy(merge);
        Assert.Equal(("把韩松并进林舟？", "韩松归档。"), (service.Effects.Asked!.Title, service.Effects.Asked.Text));
        Assert.Empty(service.Sent);
        service.Effects.Yes = true;
        await store.AcceptTidy(merge);
        Assert.Equal((true, "并好了"), (service.Sent[0].Body["accept"].Bool, root.Toast));
    });

    [Fact]
    public void A_new_one_starts_on_the_default_agent() => With((root, _, _) =>
    {
        root.NewEmployee();
        var edit = Assert.IsType<EmployeeSheet>(root.Sheet).Edit;
        Assert.Equal(("claude", "", "新数字员工", false), (edit.Draft["agent"].Str, edit.Id, edit.Name, edit.Dirty));
        Assert.Equal((true, SettingsTab.Employees), (root.ShowingSettings, root.SettingsTab));
        return Task.CompletedTask;
    });

    [Fact]
    public void A_preset_is_saved_as_itself_and_deleted_once_the_person_agrees() => With(async (root, _, service) =>
    {
        service.Says("/api/setup/presets", """{"id":"duo"}""");
        Assert.Equal("duo", await root.SavePreset("duo", "二人组", root.Preset("duo")!.Crew with { Preset = "duo" }));
        var sent = service.Sent[0].Body;
        Assert.Equal(("duo", "二人组", "lin", true), (sent["id"].Str, sent["name"].Str, sent["lead"]["employee"].Str, sent["preset"].IsNull));
        Assert.False(await root.RemovePreset("duo"));
        Assert.Equal("两个项目会改用别人。", service.Effects.Asked?.Text);
        service.Effects.Yes = true;
        service.Says("/api/setup/presets/duo", "{}");
        Assert.True(await root.RemovePreset("duo"));
    });
}
