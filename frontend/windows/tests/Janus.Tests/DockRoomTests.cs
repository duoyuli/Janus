using Janus.State;

namespace Janus.Tests;

/// <summary>What waits over a composer, in the room there is.</summary>
public sealed class DockRoomTests
{
    /// <summary>The room there is, what the request needs and what else waits; what all of it gets, and the request.</summary>
    [Theory]
    [InlineData(700, 180, 0, 390, 390)]
    [InlineData(700, 180, 40, 390, 350)]
    // The smallest window: the conversation gives way.
    [InlineData(384, 180, 0, 180, 180)]
    [InlineData(384, 180, 40, 220, 180)]
    // More answers than fit: the whole scrolls, and none of them is cut from the request.
    [InlineData(384, 400, 0, 234, 400)]
    [InlineData(230, 180, 0, 80, 180)]
    // Not even the least of it beside the composer, as in a panel of a window at 200%: it scrolls with the composer.
    [InlineData(229, 180, 0, double.PositiveInfinity, 180)]
    [InlineData(100, 0, 40, double.PositiveInfinity, 0)]
    public void A_request_keeps_its_answers_in_view(double room, double card, double others, double dock, double most) => Assert.Equal(new DockRoom(dock, most), DockRoom.Of(room, card, others));
}
