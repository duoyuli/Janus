using Janus.Base;
using Janus.State;
using Janus.Wire;

namespace Janus.Tests;

public sealed class TeamTests
{
    /// <summary>A minute of work, an hour in which nobody worked drawn as half a minute, then half a minute more.</summary>
    private static readonly TeamView Task = new(Json.Parse("""
        {"run":{"status":"running","paused":true,"goal":"做账本","goalNow":"做账本，带导出"},"actions":{"resume":{"ok":true},"pause":{"ok":false,"why":"已经暂停了"}},
         "timeline":{"from":0,"to":3690000,"now":3690000,"line":"1 人在做","ticks":[{"at":0,"label":"10:00"},{"at":1000,"label":"10:01"}],
           "gaps":[{"from":60000,"to":3660000,"shown":30000,"label":"停了 1 小时"}],
           "tracks":[{"member":"lead","name":"林舟","segments":[{"title":"规划","startedAt":0,"endedAt":60000,"state":"done"}]},
                     {"member":"han","name":"韩松","segments":[
                       {"subtask":"T1","attempt":1,"title":"表结构","startedAt":0,"endedAt":30000,"state":"done","pill":{"text":"进行中","tone":"blue"}},
                       {"subtask":"T1","attempt":1,"title":"表结构","startedAt":30000,"endedAt":60000,"state":"waiting","pill":{"text":"等你审批","tone":"amber"}},
                       {"subtask":"T1","attempt":2,"title":"表结构","startedAt":3660000,"state":"来自以后"}]}]},
         "subtasks":[{"id":"T1","title":"表结构","member":"han","attemptLabel":"第 2 次","pill":{"text":"进行中","tone":"blue"},"accept":["能建表"],
                      "attempts":[{"n":1,"pill":{"text":"失败","tone":"red"},"problem":{"title":"超时"}},{"n":2}]}],
         "members":[{"id":"lead","lead":true},{"id":"han","line":"在做 T1","stats":"本次 0/1"}],
         "page":{"subtasks":{"T1":{"downstream":["T2"],"env":[{"label":"目录","value":"repo"}]}}}}
        """));

    [Fact]
    public void A_task_is_read_with_its_work_its_people_and_what_can_be_done()
    {
        Assert.Equal((true, "做账本，带导出", false), (Task.Paused, Task.Goal, Task.Waits));
        Assert.Equal((true, false, "已经暂停了"), (Task.May("resume"), Task.May("pause"), Task.WhyNot("pause")));
        Assert.False(Task.May("cancel"));
        var one = Task.Subtask("T1")!;
        Assert.Equal(("第 2 次 · 进行中", "超时"), (one.Standing, one.Tries[0].Problem?.Title));
        Assert.Equal(["T2"], Task.Page("T1").Downstream);
        Assert.Equal("在做 T1 · 本次 0/1", Task.Line("han")!.Doing);
        Assert.Null(Task.Subtask("T9"));
    }

    [Theory]
    [InlineData("""{"run":{"status":"queued"}}""", true)]
    [InlineData("""{"run":{"status":"cancelled"}}""", true)]
    [InlineData("""{"run":{"status":"cancelled"},"members":[{"id":"lead"}]}""", false)]
    [InlineData("""{"run":{"status":"running"}}""", false)]
    public void Only_one_nobody_started_has_no_conversation(string view, bool waits) => Assert.Equal(waits, new TeamView(Json.Parse(view)).Waits);

    [Fact]
    public void A_long_rest_takes_only_what_it_is_shown_as()
    {
        var lanes = new Lanes(Task.Timeline!, 1200);
        Assert.Equal([0, 600, 900, 1200], new double[] { 0, 60000, 3660000, 3690000 }.Select(at => Math.Round(lanes.X(at), 6)));
        // Past what was read, the present waits at its end.
        Assert.Equal(1200, lanes.Present(9e9));
        Assert.Null(new Lanes(Task.Timeline! with { Live = false }, 1200).Present(0));
        // The second tick would touch the first.
        Assert.Equal(["停了 1 小时", "10:00"], lanes.Labels().Select(l => l.Text));
        // Narrow, the rest has no room for its words.
        Assert.DoesNotContain("停了 1 小时", new Lanes(Task.Timeline!, 200).Labels().Select(l => l.Text));
    }

    [Fact]
    public void Work_is_handed_out_once_for_each_try()
    {
        var track = Task.Timeline!.Tracks[1];
        Assert.Equal([true, false, true], Lanes.Blocks(track).Select(b => b.HandedOut));
        Assert.Equal(("han", 2), Lanes.Newest(Task.Timeline, "T1"));
        Assert.Null(Lanes.Newest(Task.Timeline, "T9"));
        // A state from a later service is drawn as work that is over.
        Assert.Equal(Timeline.States.Done, track.Segments[2].State);
    }
}
