namespace Janus.Base;

public static class Order
{
    /// <summary>Make <paramref name="there"/> what <paramref name="wanted"/> is, in its order. One that stays is taken out and put back only where it has to be, and <paramref name="held"/> never:
    /// on screen that would take the focus from it, with the words an input method is composing.</summary>
    /// <param name="wanted">Each once.</param>
    public static void Put<T>(IList<T> there, IReadOnlyList<T> wanted, T? held) where T : class
    {
        for (var i = there.Count - 1; i >= 0; i--)
            if (!wanted.Contains(there[i])) there.RemoveAt(i);
        for (var i = 0; i < wanted.Count; i++)
        {
            if (i < there.Count && ReferenceEquals(there[i], wanted[i])) continue;
            if (ReferenceEquals(wanted[i], held) && there.IndexOf(wanted[i]) is var at && at > i)
            {
                // Those before it come back at their own place, further down.
                while (at-- > i) there.RemoveAt(i);
                continue;
            }
            there.Remove(wanted[i]);
            there.Insert(i, wanted[i]);
        }
    }
}
