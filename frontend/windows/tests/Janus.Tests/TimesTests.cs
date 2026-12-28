using Janus.Base;

namespace Janus.Tests;

public sealed class TimesTests
{
    private static double At(int year, int month, int day, int hour, int minute = 0) => new DateTimeOffset(new DateTime(year, month, day, hour, minute, 0, DateTimeKind.Local)).ToUnixTimeMilliseconds();

    [Fact]
    public void A_moment_is_said_by_its_day()
    {
        using var chinese = new InLanguage(AppLanguage.Chinese);
        var now = At(2026, 12, 27, 0, 30);
        Assert.Equal("今天 00:05", Format.When(At(2026, 12, 27, 0, 5), now));
        Assert.Equal("昨天 23:55", Format.When(At(2026, 12, 26, 23, 55), now));
        Assert.Equal("明天 09:00", Format.When(At(2026, 12, 28, 9), now));
        Assert.Equal("3月2日 09:00", Format.When(At(2026, 3, 2, 9), now));
        Assert.Equal("2027年1月2日 09:00", Format.When(At(2027, 1, 2, 9), now));
        using var english = new InLanguage(AppLanguage.English);
        Assert.Equal("Mar 2, 09:00", Format.When(At(2026, 3, 2, 9), now));
    }

    [Fact]
    public void How_long_ago_is_said_until_it_is_a_day()
    {
        using var chinese = new InLanguage(AppLanguage.Chinese);
        var now = At(2026, 12, 27, 12);
        Assert.Equal(["刚刚", "59 秒前", "59 分钟前", "23 小时前", "昨天 12:00"],
            new double[] { -5, 59, 59 * 60 + 59, 86399, 86400 }.Select(s => Format.Ago(now - s * 1000, now)));
    }
}
