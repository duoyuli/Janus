namespace Janus.Base;

/// <summary>The order of a thing's reads. Reads of the same thing overlap and their answers come back in any order: one
/// goes in unless a read started after it already put its own in; a newer read that failed leaves the older
/// answer to go in.</summary>
public sealed class ReadOrder
{
    private readonly Dictionary<string, (int Started, int Landed)> reads = [];

    /// <summary>A read of <paramref name="key"/> begins; its number.</summary>
    public int Begin(string key)
    {
        var (started, landed) = reads.GetValueOrDefault(key);
        reads[key] = (started + 1, landed);
        return started + 1;
    }

    /// <summary>Read <paramref name="n"/> answered: whether its answer goes in.</summary>
    public bool Land(string key, int n)
    {
        if (Superseded(key, n)) return false;
        reads[key] = (reads.GetValueOrDefault(key).Started, n);
        return true;
    }

    /// <summary>Whether a read started after read <paramref name="n"/> has put its answer in.</summary>
    public bool Superseded(string key, int n) => reads.GetValueOrDefault(key).Landed > n;
}
