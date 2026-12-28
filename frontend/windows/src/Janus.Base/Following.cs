using System.Collections.ObjectModel;

namespace Janus.Base;

public static class Following
{
    /// <summary>Make <paramref name="shown"/> the same as <paramref name="now"/>, touching only what is between the rows both begin with and those both end with: a list
    /// drawn from it keeps its place.</summary>
    public static void Follow<T>(this ObservableCollection<T> shown, IReadOnlyList<T> now)
    {
        var same = EqualityComparer<T>.Default;
        int start = 0, end = 0;
        while (start < shown.Count && start < now.Count && same.Equals(shown[start], now[start])) start++;
        while (end < shown.Count - start && end < now.Count - start && same.Equals(shown[^(end + 1)], now[^(end + 1)])) end++;
        while (shown.Count > now.Count) shown.RemoveAt(shown.Count - end - 1);
        for (var i = start; i < now.Count - end; i++)
        {
            if (shown.Count < now.Count) shown.Insert(i, now[i]);
            else if (!same.Equals(shown[i], now[i])) shown[i] = now[i];
        }
    }
}
