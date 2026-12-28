using Janus.State;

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

    [Fact]
    public void Nothing_said_takes_nothing() => Assert.Equal((0, 0), (WholeLines.Cut([], 100), WholeLines.Of([], 3)));
}
