using Janus.Base;
using static Janus.Tests.OneThread;

namespace Janus.Tests;

/// <summary>A switch turned again before the first turn is answered, as the person does when nothing seems to happen.</summary>
public sealed class TurningTests
{
    private readonly List<TaskCompletionSource<bool>> saves = [];

    private Task<bool?> Turn(Turning turning, bool on) => turning.Turn(on, _ =>
    {
        saves.Add(new());
        return saves[^1].Task;
    });

    [Fact]
    public void One_that_was_not_saved_goes_back() => Run(async () =>
    {
        var turning = new Turning(saved: false);
        Assert.False(await turning.Turn(true, _ => Task.FromResult(false)));
        Assert.True(await turning.Turn(true, _ => Task.FromResult(true)));
        Assert.True(await turning.Turn(false, _ => Task.FromResult(false)));
    });

    [Fact]
    public void Turned_there_and_back_with_neither_saved_it_is_as_it_was() => Run(async () =>
    {
        var turning = new Turning(saved: false);
        var (there, back) = (Turn(turning, true), Turn(turning, false));
        saves[0].SetResult(false);
        Assert.Null(await there);
        saves[1].SetResult(false);
        Assert.False(await back);
    });

    [Fact]
    public void The_last_one_saved_counts_whichever_is_answered_first() => Run(async () =>
    {
        var turning = new Turning(saved: false);
        var (first, second, third) = (Turn(turning, true), Turn(turning, false), Turn(turning, true));
        saves[2].SetResult(false);
        Assert.Null(await third);
        saves[1].SetResult(true);
        Assert.Null(await second);
        saves[0].SetResult(true);
        Assert.False(await first);
    });
}
