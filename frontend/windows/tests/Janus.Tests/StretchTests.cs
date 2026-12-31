using Janus.State;

namespace Janus.Tests;

/// <summary>Which rows of a long conversation are made.</summary>
public sealed class StretchTests
{
    private static List<string> Said(int from, int to) => [.. Enumerable.Range(from, to - from).Select(i => $"m{i}")];

    [Fact]
    public void The_newest_are_made_and_older_ones_a_batch_at_a_time()
    {
        var made = new Stretch<string, string>(30, id => id);
        Assert.Equal((0, 0, 370), (made.Start([]), made.Start(Said(0, 30)), made.Start(Said(0, 400))));
        made.Earlier(Said(0, 400));
        Assert.Equal((true, 340), (made.Held, made.Start(Said(0, 400))));
        // What arrives pushes nothing out over what is read, and what went at the other end moves it along.
        Assert.Equal((340, 330), (made.Start(Said(0, 410)), made.Start(Said(10, 410))));
        made.Release();
        Assert.Equal((false, 380), (made.Held, made.Start(Said(0, 410))));
    }

    [Fact]
    public void Reaching_a_row_leaves_out_none_that_was_made()
    {
        var made = new Stretch<string, string>(30, id => id);
        made.Reach(Said(0, 100), 95);
        Assert.Equal(70, made.Start(Said(0, 100)));
        made.Reach(Said(0, 100), 12);
        Assert.Equal(12, made.Start(Said(0, 100)));
        made.Earlier(Said(0, 100));
        Assert.Equal(0, made.Start(Said(0, 100)));
    }

    [Fact]
    public void A_page_that_opened_with_a_few_makes_more_of_the_newest()
    {
        var made = new Stretch<string, string>(8, id => id);
        Assert.Equal(92, made.Start(Said(0, 100)));
        made.Batch = 30;
        Assert.Equal((false, 70), (made.Held, made.Start(Said(0, 100))));
        made.Earlier(Said(0, 100));
        Assert.Equal(40, made.Start(Said(0, 100)));
    }

    /// <summary>The first one made is gone, with the week it was of or as all was cleared: the newest are.</summary>
    [Fact]
    public void The_newest_are_made_once_the_first_is_gone()
    {
        var made = new Stretch<string, string>(30, id => id);
        made.Earlier(Said(0, 100));
        Assert.Equal((20, 0, 0), (made.Start(Said(50, 100)), made.Start(Said(90, 100)), made.Start([])));
        made.Earlier([]);
        Assert.Equal(40, made.Start(Said(0, 100)));
    }
}
