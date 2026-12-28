using Janus.Base;

namespace Janus.Tests;

public sealed class AgentMarksTests
{
    [Fact]
    public void Numbers_that_touch_are_taken_apart_and_an_arcs_flags_too()
    {
        Assert.Equal("M 4.709 15.955 l 4.72 -2.647 .08 -.23 z", AgentMarks.Spaced("M4.709 15.955l4.72-2.647.08-.23z"));
        Assert.Equal("a 2.97 2.97 0 0 1 -.104 -.729 .797 .797 0 0 0 -.856 0 L 1 2", AgentMarks.Spaced("a2.97 2.97 0 01-.104-.729.797.797 0 00-.856 0L1,2"));
    }

    [Theory]
    [InlineData("claude", 1, "#D97757"), InlineData("codex", 1, null), InlineData("grok", 1, null), InlineData("opencode", 1, null), InlineData("pi", 2, null)]
    [InlineData("github", 1, null), InlineData("gmail", 1, null), InlineData("notion", 1, null)]
    public void Every_kind_has_its_mark(string kind, int shapes, string? color)
    {
        var mark = AgentMarks.Shapes(kind);
        Assert.Equal(shapes, mark.Count);
        Assert.All(mark, s => Assert.Equal(color, s.Color));
    }

    [Fact]
    public void One_is_a_picture_and_an_unknown_kind_has_none()
    {
        using var picture = AgentMarks.Picture("antigravity");
        Assert.NotNull(picture);
        Assert.Empty(AgentMarks.Shapes("antigravity"));
        Assert.Empty(AgentMarks.Shapes("someone-new"));
        Assert.Null(AgentMarks.Picture("someone-new"));
    }
}
