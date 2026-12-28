using Janus.Base;
using Janus.State;
using Janus.Wire;

namespace Janus.Tests;

public sealed class GoingToARowTests
{
    [Fact]
    public void A_moment_of_the_timeline_is_the_turn_that_went_on_then()
    {
        var talk = new Conversation(SessionTarget.Lead);
        Assert.Null(talk.TurnAt(0));
        talk.Take(new RecordView(Json.Of(("sessions", Json.Of(("member:lead", Json.Of(("rows", Json.List(Enumerable.Range(1, 100).Select(i => Json.Of(("kind", "head"), ("id", i), ("turn", i), ("start", i * 10000))))))))))));
        Assert.Equal([1, 3, 4, 100], new double[] { 0, 28500, 39000, 9e9 }.Select(at => talk.TurnAt(at)!.Value));
        Assert.Equal(40, talk.Start);
    }
}

public sealed class SidePanelTests
{
    [Fact]
    public void The_panel_keeps_who_was_looked_at_and_closes_in_steps()
    {
        var panel = new SidePanel();
        panel.Full = true;
        Assert.False(panel.Full);
        panel.Show(new PanelTab.Subtask("T1"));
        panel.Show(new PanelTab.Plan());
        Assert.Equal((new PanelTab.Plan(), new PanelTab.Subtask("T1")), (panel.Open, panel.Focus));
        panel.Full = true;
        Assert.True(panel.Leave());
        Assert.Equal((false, new PanelTab.Plan()), (panel.Full, panel.Open));
        Assert.True(panel.Leave());
        Assert.Null(panel.Open);
        Assert.False(panel.Leave());
        panel.Toggle(new PanelTab.Changes());
        panel.Full = true;
        panel.Toggle(new PanelTab.Changes());
        Assert.Equal((null, false), (panel.Open, panel.Full));
    }

    [Fact]
    public void What_is_asked_for_in_the_conversation_is_not_left_under_the_panel()
    {
        var panel = new SidePanel();
        panel.Show(new PanelTab.Plan());
        panel.Full = true;
        panel.Uncover();
        Assert.Equal((false, new PanelTab.Plan()), (panel.Full, panel.Open));
        panel.Covers = true;
        panel.Uncover();
        Assert.Null(panel.Open);
    }

    [Fact]
    public void What_the_panel_shows_is_the_conversation_beside_the_leads() => OneThread.Run(async () =>
    {
        var model = new RecordModel(new FakeService().Store(), "r1", Owner.Run);
        model.Panel.Show(new PanelTab.Subtask("T1"));
        Assert.Equal("subtask:T1", model.Beside?.Target.Key);
        model.Panel.Show(new PanelTab.Plan());
        Assert.Null(model.Beside);
        model.Close();
        await Task.CompletedTask;
    });

    [Fact]
    public void The_leads_conversation_is_not_shown_twice()
    {
        Assert.Null(new PanelTab.Member("lead").Session);
        Assert.Equal("member:han", new PanelTab.Member("han").Session?.Key);
        Assert.Equal("subtask:T1", new PanelTab.Subtask("T1").Session?.Key);
        Assert.Null(new PanelTab.Changes().Session);
    }

    [Fact]
    public void A_card_opens_the_conversation_it_names() => OneThread.Run(async () =>
    {
        var model = new RecordModel(new FakeService().Store(), "r1", Owner.Run);
        IRecord record = model;
        record.OpenSession(Named("subtask:T1")!);
        Assert.Equal(new PanelTab.Subtask("T1"), model.Panel.Open);
        record.OpenSession(Named("member:han")!);
        Assert.Equal(new PanelTab.Member("han"), model.Panel.Open);
        model.Panel.Close();
        record.OpenSession(Named("member:lead")!);
        Assert.Null(model.Panel.Open);
        model.Close();
        await Task.CompletedTask;

        static SessionTarget? Named(string key) => new AskCard(Json.Of(("session", key))).Session;
    });

    [Fact]
    public void The_time_of_a_tasks_event_opens_the_log_there_and_a_chat_has_none() => OneThread.Run(async () =>
    {
        var store = new FakeService().Store();
        var (task, chat) = (new RecordModel(store, "r1", Owner.Run), new RecordModel(store, "s1", Owner.Solo));
        // What was filtered before does not hide it.
        (task.Audit.Category, task.Audit.Subtask) = ("messages", "T2");
        ((IRecord)task).Audited!(7);
        Assert.Equal((new PanelTab.Audit(), 7, AuditLog.Everything, ""), (task.Panel.Open, task.Audit.Selected, task.Audit.Category, task.Audit.Subtask));
        Assert.Null(((IRecord)chat).Audited);
        task.Close();
        chat.Close();
        await Task.CompletedTask;
    });

    [Theory]
    [InlineData("")]
    [InlineData("lead")]
    [InlineData("member:")]
    [InlineData("loop:T1")]
    public void A_name_of_no_conversation_opens_none(string key) => Assert.Null(SessionTarget.Of(key));
}
