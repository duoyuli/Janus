using System.Collections.ObjectModel;
using Janus.Base;

namespace Janus.Tests;

/// <summary>A list on screen brought to what it is now, around the row the person writes in.</summary>
public sealed class OrderTests
{
    /// <summary>What was taken out while <paramref name="was"/> became <paramref name="wanted"/>, which it has to be then.</summary>
    private static List<string> Out(string was, string wanted, string? held)
    {
        static string[] Each(string s) => [.. s.Select(c => string.Intern($"{c}"))];
        var (there, gone) = (new ObservableCollection<string>(Each(was)), new List<string>());
        there.CollectionChanged += (_, e) => { foreach (string one in e.OldItems ?? Array.Empty<string>()) gone.Add(one); };
        Order.Put(there, Each(wanted), held is null ? null : string.Intern(held));
        Assert.Equal(wanted, string.Concat(there));
        return gone;
    }

    [Theory]
    [InlineData("ab", "b", "a")]
    [InlineData("abc", "bc", "a")]
    [InlineData("ab", "bc", "a")]
    [InlineData("b", "ab", "")]
    [InlineData("abc", "xbc", "a")]
    public void The_row_in_use_stays_as_others_come_and_go(string was, string wanted, string gone) => Assert.Equal(gone, string.Concat(Out(was, wanted, "b")));

    [Fact]
    public void It_is_never_taken_out_however_the_rows_are_moved()
    {
        foreach (var was in Orders("abcd"))
            foreach (var wanted in Orders("bcde").Concat(Orders("abc")))
                Assert.DoesNotContain("c", Out(was, wanted, "c"));
    }

    /// <summary>One that is not wanted any more goes, in use or not.</summary>
    [Fact]
    public void A_row_that_is_gone_is_taken_out_even_in_use()
    {
        Assert.Equal(["b"], Out("abc", "ac", "b"));
        Assert.Equal(["b"], Out("ab", "a", null));
        Assert.Empty(Out("abc", "abc", null));
        Assert.Equal(3, Out("abc", "", "b").Count);
    }

    private static IEnumerable<string> Orders(string of) => of.Length < 2 ? [of] : of.SelectMany((c, i) => Orders(of.Remove(i, 1)).Select(rest => c + rest));
}
