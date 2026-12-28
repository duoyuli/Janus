using Janus.Base;

namespace Janus.Tests;

/// <summary>Where words that do not all fit are cut.</summary>
public sealed class WholeLinesTests
{
    /// <summary>Two lines, a gap, and two that stand side by side with another a little lower.</summary>
    private static readonly (double, double)[] Lines = [(0, 18), (18, 36), (46, 64), (50, 70), (80, 98)];

    [Theory]
    [InlineData(200, 98)]
    [InlineData(97, 70)]
    // Through one that stands beside it is through a line too.
    [InlineData(66, 36)]
    [InlineData(35.9, 18)]
    [InlineData(10, 0)]
    public void The_cut_is_under_a_line(double room, double cut) => Assert.Equal(cut, WholeLines.Cut(Lines, room));

    [Theory]
    [InlineData(1, 18)]
    [InlineData(4, 70)]
    [InlineData(9, 98)]
    public void The_first_lines_take_what_they_take(int count, double room) => Assert.Equal(room, WholeLines.Of(Lines, count));

    /// <summary>Characters of a font that stands in are taller than the lines are far apart.</summary>
    [Fact]
    public void Lines_that_reach_into_each_other_are_cut_between_too()
    {
        (double, double)[] said = [(0, 17), (15, 32), (30, 47), (45, 62)];
        Assert.Equal(0, WholeLines.Cut(said, 50));
        var apart = WholeLines.Apart(said);
        Assert.Equal([(0, 15), (15, 30), (30, 45), (45, 62)], apart);
        Assert.Equal((45, 62), (WholeLines.Cut(apart, 50), WholeLines.Cut(apart, 62)));
    }

    /// <summary>Ten lines, 15 apart, read on from a page that ended through the third.</summary>
    [Theory]
    [InlineData(0, 40, 50, 30, 45)]
    [InlineData(0, 45, 50, 45, 45)]
    // The last page begins at a line too, and is as full as it can be.
    [InlineData(60, 105, 50, 105, 45)]
    [InlineData(75, 120, 50, 105, 45)]
    public void The_next_page_is_whole_lines(double top, double seen, double room, double from, double height) =>
        Assert.Equal((from, height), WholeLines.Next([.. Enumerable.Range(0, 10).Select(i => (i * 15.0, i * 15.0 + 15))], top, seen, 150, room));

    [Fact]
    public void One_taller_than_a_page_is_read_on() => Assert.Equal((50, 50), WholeLines.Next([(0, 200)], 0, 50, 200, 50));

    [Fact]
    public void Nothing_said_takes_nothing() => Assert.Equal((0, 0), (WholeLines.Cut([], 100), WholeLines.Of([], 3)));
}
