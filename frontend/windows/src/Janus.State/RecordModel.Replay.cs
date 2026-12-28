namespace Janus.State;

/// <summary>The page as it was at an earlier event: read only, and drawn from what the server works out of the log up to there.</summary>
public sealed partial class RecordModel
{
    /// <summary>The moment <see cref="View"/> is of.</summary>
    private int? drawn;
    /// <summary>Whether the record itself is live, which the page does not say of an earlier moment.</summary>
    private bool lives;

    /// <summary>The event the page stands at; null while it shows how things are now.</summary>
    public int? Replay { get; private set => Set(ref field, value); }

    /// <summary>Show the page as it was at event <paramref name="at"/>, or how it is now again. The record is followed all the while.</summary>
    public void GoTo(int? at)
    {
        int? to = at is { } seq ? Math.Clamp(seq, 1, Math.Max(1, last)) : null;
        if (to == Replay) return;
        Replay = to;
        // Nothing can be done in the past. Back in the present, once that is on the page.
        if (to is not null) Live = false;
        News();
    }

    /// <summary>The record is live, or no longer.</summary>
    private void Lives(bool on)
    {
        lives = on;
        Live = on && Replay is null && drawn is null;
    }
}
