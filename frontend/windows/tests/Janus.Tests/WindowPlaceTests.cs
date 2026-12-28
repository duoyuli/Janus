using Janus.Base;

namespace Janus.Tests;

public sealed class WindowPlaceTests
{
    private static readonly WindowPlace Screen = new(0, 0, 1920, 1040);

    [Fact]
    public void A_window_comes_back_where_it_was_left()
    {
        var defaults = new Defaults();
        Assert.Null(WindowPlace.Read(defaults, "janus.window"));
        var left = new WindowPlace(-1200, 40, 1100, 700, 1.5, Filled: true);
        left.Keep(defaults, "janus.window");
        Assert.Equal(left, WindowPlace.Read(defaults, "janus.window"));
        Assert.Null(WindowPlace.Read(defaults, "janus.window.document"));
        defaults.Set("janus.window", Json.Of(("x", 1), ("y", 1), ("width", 0), ("height", 700), ("scale", 1)));
        Assert.Null(WindowPlace.Read(defaults, "janus.window"));
        defaults.Set("janus.window", "large");
        Assert.Null(WindowPlace.Read(defaults, "janus.window"));
    }

    [Theory]
    [InlineData(100, 80, 1100, 700, 100, 80, 1100, 700)]
    // The screen it was on is gone: to the edge of the one there is.
    [InlineData(-1500, 200, 1100, 700, 0, 200, 1100, 700)]
    [InlineData(2500, 900, 1100, 700, 820, 340, 1100, 700)]
    // Larger than the screen there is now.
    [InlineData(300, 100, 3000, 2000, 0, 0, 1920, 1040)]
    public void It_is_put_where_all_of_it_is_seen(int x, int y, int width, int height, int atX, int atY, int atWidth, int atHeight) =>
        Assert.Equal(new(atX, atY, atWidth, atHeight), new WindowPlace(x, y, width, height).Within(Screen));

    /// <summary>Opened the first time on a screen of 1440×900 beside its taskbar, where Windows put it (seen: 190, 182), at 100 % and at 150 %.</summary>
    [Theory]
    [InlineData(1, 852, 190, 52, 1180, 800)]
    [InlineData(1.5, 828, 0, 0, 1440, 828)]
    public void The_first_time_it_is_within_the_screen_too(double scale, int free, int atX, int atY, int atWidth, int atHeight) =>
        Assert.Equal(new(atX, atY, atWidth, atHeight, scale), new WindowPlace(190, 182, (int)(1180 * scale), (int)(800 * scale), scale).Within(new(0, 0, 1440, free)));

    [Theory]
    [InlineData(1, 1.5, 1650, 1050)]
    [InlineData(2, 1, 550, 350)]
    [InlineData(1.25, 1.25, 1100, 700)]
    public void It_is_as_large_to_the_eye_on_a_screen_of_another_scale(double was, double now, int width, int height) =>
        Assert.Equal(new(100, 80, width, height, now), new WindowPlace(100, 80, 1100, 700, was).At(now));

    [Fact]
    public void A_second_one_does_not_cover_the_first() => Assert.Equal(new(128, 108, 880, 720), new WindowPlace(100, 80, 880, 720).Beside(28));
}
