using System.Collections.ObjectModel;
using Janus.Base;

namespace Janus.Tests;

/// <summary>A list drawn row by row takes only the changes.</summary>
public sealed class FollowingTests
{
    [Theory]
    [InlineData("abcd", "abcd", 0)]
    [InlineData("abcd", "abxycd", 2)]
    [InlineData("abxycd", "abcd", 2)]
    [InlineData("abcd", "abxd", 1)]
    [InlineData("axxb", "aybcc", 5)]
    [InlineData("aaa", "aa", 1)]
    [InlineData("", "ab", 2)]
    [InlineData("ab", "", 2)]
    public void Only_what_is_between_changes(string before, string after, int most)
    {
        var shown = new ObservableCollection<char>(before);
        var changes = 0;
        shown.CollectionChanged += (_, _) => changes++;
        shown.Follow([.. after]);
        Assert.Equal(after, string.Concat(shown));
        Assert.True(changes <= most, $"{changes} changes");
    }
}
