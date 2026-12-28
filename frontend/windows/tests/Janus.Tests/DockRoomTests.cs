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
    // It goes before the composer, and is no taller than what is seen: its answers are at its foot.
    [InlineData(320, 210, 0, double.PositiveInfinity, 210)]
    [InlineData(222, 233, 0, double.PositiveInfinity, 208)]
    [InlineData(222, 233, 40, double.PositiveInfinity, 168)]
    // So much waits over it that it is scrolled to: then it has all that is seen.
    [InlineData(222, 233, 300, double.PositiveInfinity, 208)]
    [InlineData(100, 0, 40, double.PositiveInfinity, 0)]
    public void A_request_keeps_its_answers_in_view(double room, double card, double others, double dock, double most) => Assert.Equal(new DockRoom(dock, most), DockRoom.Of(room, card, others));
}
