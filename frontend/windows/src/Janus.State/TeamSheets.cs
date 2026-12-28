using Janus.Wire;

namespace Janus.State;

/// <summary>Who is on a task, to add to and take from. The lead of one under way stays.</summary>
public sealed record CrewSheet : Sheet
{
    public CrewSheet(RecordModel run) : base("crew")
    {
        (Run, Now) = (run, run.Crew);
        Draft = new(run.Root, run.Root.Settled(Now), leadStays: true);
    }

    public RecordModel Run { get; }
    public Crew Now { get; }
    public CrewDraft Draft { get; }
}

/// <summary>The goal of a task whole, to read and to change.</summary>
public sealed record GoalSheet(RecordModel Run) : Sheet("goal");
