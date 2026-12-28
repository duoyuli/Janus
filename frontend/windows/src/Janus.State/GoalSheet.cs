namespace Janus.State;

/// <summary>The goal of a task whole, to read and to change.</summary>
public sealed record GoalSheet(RecordModel Run) : Sheet("goal");
