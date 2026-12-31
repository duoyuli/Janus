using Janus.Base;

namespace Janus.State;

/// <summary>What the person did in the window and can take back, whatever it was: Ctrl+Z takes back the last of it, Ctrl+Y does that again. Who puts something here takes it out once it is out of
/// sight (<see cref="Forget(object)"/>): nothing changes where the person does not see it.</summary>
public sealed class UndoStack
{
    /// <param name="Owner">Whose it is, to forget all of those at once.</param>
    /// <param name="Name">What was done, as the menu says it after 「撤销」.</param>
    /// <param name="Take">Takes it back; what that made to be taken back in turn, null where it cannot be done again.</param>
    public sealed record Step(object Owner, string Name, Func<Step?> Take);

    private readonly List<Step> done = [], undone = [];

    /// <summary>What Ctrl+Z takes back; null when there is nothing.</summary>
    public Step? Last => done.Count > 0 ? done[^1] : null;
    /// <summary>What Ctrl+Y does again.</summary>
    public Step? Next => undone.Count > 0 ? undone[^1] : null;

    /// <summary>The person did something: what was undone before is not done again after it.</summary>
    public void Did(Step step)
    {
        done.Add(step);
        undone.Clear();
    }

    public void Undo() => Move(done, undone);

    public void Redo() => Move(undone, done);

    private static void Move(List<Step> from, List<Step> to)
    {
        if (from.Count == 0) return;
        var step = from[^1];
        from.RemoveAt(from.Count - 1);
        if (step.Take() is { } back) to.Add(back);
    }

    public void Forget(object owner)
    {
        foreach (var steps in new[] { done, undone }) steps.RemoveAll(s => s.Owner == owner);
    }

    public void Clear()
    {
        done.Clear();
        undone.Clear();
    }

    /// <summary>It was taken back another way.</summary>
    public void Forget(Step step) => done.Remove(step);
}
