namespace Janus.State;

/// <summary>Which rows of a conversation its page makes: the newest <paramref name="batch"/>, and what is older a batch at a time as it is asked for. To make them all holds the window up for seconds once
/// there are hundreds.</summary>
/// <param name="id">What a row is found again by, among others that came or went.</param>
public sealed class Stretch<TRow, TId>(int batch, Func<TRow, TId> id) where TId : IEquatable<TId>
{
    private readonly record struct Place(TId Id);

    private Place? from;

    /// <summary>How many of the newest, and how many more each time older ones are asked for.</summary>
    public int Batch { get; set; } = batch;

    /// <summary>It begins at a row that stays the first, whatever arrives at the end.</summary>
    public bool Held => from is not null;

    /// <summary>The place in <paramref name="rows"/> of the first one made.</summary>
    public int Start(IReadOnlyList<TRow> rows)
    {
        if (from is { } held)
            for (var i = 0; i < rows.Count; i++)
                if (id(rows[i]).Equals(held.Id)) return i;
        return Math.Max(0, rows.Count - Batch);
    }

    /// <summary>One batch more.</summary>
    public void Earlier(IReadOnlyList<TRow> rows) => Reach(rows, Math.Max(0, Start(rows) - Batch));

    /// <summary>The row at <paramref name="place"/> is made too, and all after it; those made already stay.</summary>
    public void Reach(IReadOnlyList<TRow> rows, int place)
    {
        if (rows.Count > 0) from = new(id(rows[Math.Min(place, Start(rows))]));
    }

    /// <summary>Only the newest batch again.</summary>
    public void Release() => from = null;
}
