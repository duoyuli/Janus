using Janus.Base;
using Janus.Platform;
using Janus.State;
using Janus.Wire;
using static Janus.Tests.OneThread;

namespace Janus.Tests;

public sealed class NotifierTests
{
    /// <summary>What Windows would show.</summary>
    private sealed class Shown : INotifications
    {
        public event Action<string>? Clicked;
        public List<string> Standing { get; } = [];
        public List<(string Key, string Title, string Text)> Posted { get; } = [];
        public void Post(string key, string title, string text)
        {
            Posted.Add((key, title, text));
            Standing.Add(key);
        }

        public void TakeBack(string key) => Standing.Remove(key);
        public void Click(string key) => Clicked?.Invoke(key);
    }

    private static Alert Of(string key, string record = "r1", Owner owner = Owner.Run) => new(key, new(record, owner), $"title {key}", $"text {key}");

    [Fact]
    public void What_waited_at_the_start_is_not_announced_and_what_comes_is_once()
    {
        var shown = new Shown();
        var notifier = new Notifier(shown);
        notifier.Update([Of("a")], null);
        Assert.Empty(shown.Posted);
        notifier.Update([Of("a"), Of("b")], null);
        notifier.Update([Of("a"), Of("b")], null);
        Assert.Equal([("b", "title b", "text b")], shown.Posted);
    }

    [Fact]
    public void The_record_before_the_person_needs_no_telling_and_another_does()
    {
        var shown = new Shown();
        var notifier = new Notifier(shown);
        notifier.Update([], null);
        notifier.Update([Of("a", "r1"), Of("b", "r2")], "r1");
        Assert.Equal(["b"], shown.Standing);
        // Not told later either: they had it before them.
        notifier.Update([Of("a", "r1"), Of("b", "r2")], null);
        Assert.Single(shown.Posted);
    }

    [Fact]
    public void One_handled_or_looked_at_is_taken_back_and_all_are_when_the_app_ends()
    {
        var shown = new Shown();
        var notifier = new Notifier(shown);
        notifier.Update([], null);
        notifier.Update([Of("a", "r1"), Of("b", "r2"), Of("c", "r3"), Of("d", "r4")], null);
        notifier.Update([Of("b", "r2"), Of("c", "r3"), Of("d", "r4")], null);
        Assert.Equal(["b", "c", "d"], shown.Standing);
        notifier.LookedAt("r2");
        Assert.Equal(["c", "d"], shown.Standing);
        notifier.Close();
        Assert.Empty(shown.Standing);
    }

    [Fact]
    public void A_click_opens_its_record_and_one_no_longer_known_opens_nothing()
    {
        var shown = new Shown();
        var notifier = new Notifier(shown);
        var opened = new List<Alert>();
        notifier.Opened += opened.Add;
        notifier.Update([], null);
        notifier.Update([Of("a", "s1", Owner.Solo)], null);
        shown.Click("other");
        shown.Click("a");
        shown.Click("a");
        Assert.Equal([Of("a", "s1", Owner.Solo)], opened);
    }

    [Fact]
    public void The_inbox_tells_of_what_the_service_says_and_takes_it_back_once_its_page_is_in_front() => Run(async () =>
    {
        var shown = new Shown();
        var service = new FakeService();
        var store = new AppStore(new Api(new("http://127.0.0.1:1"), () => "token", service), new(service.Effects, new()) { Notifier = new(shown) });
        await store.Inbox.Refresh();
        service.Says("/api/inbox", """{"alerts":[{"key":"r1/q","run":"r1","owner":"solo","title":"改价格","body":"用哪个方案？"},{"key":"r2/q","run":"r2","owner":"run","title":"发布","body":"好了"}]}""");
        await store.Inbox.Refresh();
        Assert.Equal([("r1/q", "改价格", "用哪个方案？"), ("r2/q", "发布", "好了")], shown.Posted);
        // Opened behind another window, and in front under the settings, it is not seen yet.
        store.Open(new Screen.Record("r1", Owner.Solo));
        store.OpenSettings();
        store.InFront = true;
        Assert.Equal(["r1/q", "r2/q"], shown.Standing);
        store.GoBack();
        Assert.Equal(["r2/q"], shown.Standing);
        store.Close();
    });
}
