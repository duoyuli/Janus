using Janus.Base;
using Janus.Wire;

namespace Janus.State;

/// <summary>The changes of one record: which diff is reviewed, and what is written on each, kept while the record is open.</summary>
public sealed class Reviews(IRecord record) : Observable
{
    public const string Lead = "lead";

    private readonly Dictionary<string, DiffReview> begun = [];

    /// <summary>A search waits for the typing to pause: each one reads the whole diff.</summary>
    internal TimeSpan Pause { get; init; } = TimeSpan.FromMilliseconds(300);

    public IRecord Record { get; } = record;

    public Changes Changes { get; private set => Set(ref field, value); } = Changes.None;

    /// <summary>The diff the person asked for, by its path.</summary>
    private string? asked;

    /// <summary>The one to review; null when there is none.</summary>
    public Output? Shown { get; private set => Set(ref field, value); }

    /// <summary>The page shows what <paramref name="changes"/> says now.</summary>
    public void Show(Changes changes)
    {
        Changes = changes;
        Choose();
    }

    /// <summary>Review <paramref name="output"/>; null for the whole task's.</summary>
    public void Ask(Output? output)
    {
        asked = output?.Path;
        Choose();
    }

    /// <summary>The review of <paramref name="output"/>. One saved again under its path is read again, with what was written on it.</summary>
    public DiffReview Of(Output output)
    {
        var there = begun.GetValueOrDefault(output.Path);
        return there?.Output.Equals(output) == true ? there : begun[output.Path] = new(this, output, there);
    }

    /// <summary>What is written on a diff changed: an earlier one may have been let go.</summary>
    internal void Wrote() => Choose();

    /// <summary>The one asked for, else the whole task's. Each change of the whole task's diff is another file: while something written on an earlier one is not
    /// sent, that one stays, whose lines it is about.</summary>
    private void Choose()
    {
        var one = Changes.Diffs.FirstOrDefault(d => d.Path == asked) ?? (Changes.Diffs is [var first, ..] ? first : null);
        if (one is { OfRun: true })
            one = begun.Values.Where(r => r.Output.OfRun && r.Output.Path != one.Path && r.Unsent).MinBy(r => r.Output.Seq)?.Output ?? one;
        Shown = one;
    }
}
