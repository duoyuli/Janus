using System.Net;
using Janus.Base;
using Janus.State;
using static Janus.Tests.OneThread;

namespace Janus.Tests;

/// <summary>The settings, the editor over the window, and what a problem's buttons do.</summary>
public sealed class SettingsTests
{
    private sealed record Editor(string Of) : Sheet($"editor {Of}");

    private static Problem.Target Place(string place, string? item = null) => new Problem.Target.Open(place, item);

    [Fact]
    public void The_page_last_looked_at_comes_back_and_a_part_asked_for_is_gone_to_once()
    {
        var defaults = new Defaults();
        var store = new FakeService().Store(defaults);
        Assert.Equal(SettingsTab.General, store.SettingsTab);
        store.OpenSettings(SettingsTab.Usage);
        Assert.Equal(SettingsTab.Usage, new FakeService().Store(defaults).SettingsTab);
        store.OpenSettings(SettingsSection.HostEnv);
        Assert.Equal((SettingsTab.Permissions, true), (store.SettingsTab, store.ShowingSettings));
        Assert.Equal(SettingsSection.HostEnv, store.TakeSection());
        Assert.Null(store.TakeSection());
    }

    [Fact]
    public void An_editor_shows_what_goes_wrong_in_it_and_takes_it_along() => Run(async () =>
    {
        var service = new FakeService();
        var store = service.Store();
        store.Open(new Screen.Inbox());
        store.Open(new Screen.Steward());
        store.Show(new Editor("a"));
        Assert.False(store.CanGoBack);
        store.Fail(new Problem("没存上", "", ""));
        service.Says("/api/setup", """{"message":"坏了"}""", HttpStatusCode.InternalServerError);
        await store.LoadSetup();
        Assert.All(store.Problems, p => Assert.Equal("editor a", p.Sheet));
        store.ClearSheetProblems();
        Assert.Equal("坏了", Assert.Single(store.Problems).Problem.Title);
        store.Fail(new Problem("又没存上", "", ""));
        store.CloseSheet();
        // The read that failed is the window's to tell.
        var left = Assert.Single(store.Problems);
        Assert.Equal(("setup", null), (left.Key, left.Sheet));
        Assert.True(store.CanGoBack);
    });

    [Fact]
    public void An_editor_does_not_show_what_the_window_told_before() => Run(() =>
    {
        var store = new FakeService().Store();
        store.Fail(new Problem("没删掉", "", ""));
        store.Show(new Editor("a"));
        Assert.Empty(store.ProblemsIn("editor a"));
        store.Fail(new Problem("没存上", "", ""));
        Assert.Equal("没存上", Assert.Single(store.ProblemsIn("editor a")).Problem.Title);
        store.CloseSheet();
        Assert.Equal("没删掉", Assert.Single(store.ProblemsIn(null)).Problem.Title);
        return Task.CompletedTask;
    });

    [Fact]
    public void A_problems_button_goes_where_there_is_such_a_place() => Run(async () =>
    {
        var service = new FakeService();
        service.Says("/api/setup", """{"projects":[{"id":"p1","name":"画图","path":"C:\\画图"}]}""");
        var store = service.Store();
        await store.LoadSetup();
        Assert.True(store.Can(Place("agents"), null) && store.Can(Place("project", "p1"), null));
        // What macOS has to allow, though there is a page 权限, a project that is gone, a retry with nothing to do again, a place a newer server knows.
        Assert.False(store.Can(Place("permissions"), null) || store.Can(Place("project", "gone"), null) || store.Can(new Problem.Target.Retry(), null) || store.Can(Place("moon"), null));
        store.Show(new Editor("a"));
        await store.Perform(Place("agents"), null);
        Assert.Equal((false, "editor a"), (store.ShowingSettings, store.Sheet?.Id));
        Assert.Equal("放弃未保存的更改？", service.Effects.Asked?.Title);
        service.Effects.Yes = true;
        await store.Perform(Place("agents"), null);
        Assert.Equal((true, SettingsTab.Agents), (store.ShowingSettings, store.SettingsTab));
        Assert.Null(store.Sheet);
    });

    [Fact]
    public void A_problem_is_reported_with_the_logs_it_names_and_without_them_when_the_service_is_gone() => Run(async () =>
    {
        var service = new FakeService();
        service.Says("/api/feedback/logs", """{"text":"日志里的一行"}""");
        var store = service.Store();
        var problem = new Problem("装不上", "换个网络", "ECONNRESET") { Context = "安装失败", Logs = Json.Of(("runtime", "codex")) };
        await store.Report(problem);
        Assert.Equal("codex", service.Sent.Single(s => s.Path == "/api/feedback/logs").Body["of"]["runtime"].Str);
        var said = Uri.UnescapeDataString(service.Effects.Opened.Single().Query);
        Assert.Contains("title=安装失败：装不上&", said, StringComparison.Ordinal);
        Assert.Contains("ECONNRESET", said, StringComparison.Ordinal);
        Assert.Contains("日志里的一行", said, StringComparison.Ordinal);
        service.Gone = true;
        await store.Report(problem);
        Assert.Equal(2, service.Effects.Opened.Count);
    });

    [Theory]
    [InlineData(10, 10, null)]
    [InlineData(10, 9000, "logs")]
    [InlineData(9000, 10, "all")]
    public void What_does_not_fit_the_link_goes_on_the_clipboard(int text, int logs, string? clipboard)
    {
        var (said, log) = (new string('a', text), new string('b', logs));
        var issue = Feedback.Of(said, "Janus 0", log);
        Assert.InRange(issue.Url.AbsoluteUri.Length, 1, Feedback.MaxLink);
        Assert.Equal("github.com", issue.Url.Host);
        if (clipboard is null) Assert.Null(issue.Clipboard);
        else if (clipboard == "logs") Assert.Equal(log, issue.Clipboard);
        else Assert.True(issue.Clipboard!.Contains(said, StringComparison.Ordinal) && issue.Clipboard.Contains(log, StringComparison.Ordinal));
    }
}
