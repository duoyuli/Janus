using Janus.Base;

namespace Janus.State;

/// <summary>A problem shown until it is closed: what it was the read of (<paramref name="Key"/>; null for something the person asked for), what its 「重试」 does, and
/// the sheet that was over the window (<paramref name="Sheet"/>), which shows it.</summary>
public sealed record Raised(Problem Problem, string? Key, Func<Task>? Retry, string? Sheet = null);

/// <summary>What went wrong, each shown with what to do until it is closed.</summary>
public sealed partial class AppStore
{
    private const int MostShown = 3;

    /// <summary>The reads whose failure the person closed, with what it said: the same failure stays away until that read works.</summary>
    private readonly Dictionary<string, Problem> closedReads = [];

    /// <summary>Newest last.</summary>
    public Many<Raised> Problems { get; private set => Set(ref field, value); } = [];

    /// <summary>What the sheet of <paramref name="sheet"/> shows: what went wrong since it opened. What the window told before waits there until the sheet is closed.
    /// Null for the window's.</summary>
    public IEnumerable<Raised> ProblemsIn(string? sheet) => Problems.Where(p => p.Sheet == sheet);

    public void Fail(Exception error, string? context = null, string? key = null, Func<Task>? retry = null)
    {
        // The service gone is said once, by the page, not by every read that met it. What the person asked for is answered where they asked it.
        if (key is not null && error is ApiException { Status: 0 } && ServiceLostAt is not null) return;
        Fail(Problem.Of(error) with { Context = context }, key, retry);
    }

    /// <summary>Shows <paramref name="problem"/>. One of a read replaces what that read said before.</summary>
    public void Fail(Problem problem, string? key = null, Func<Task>? retry = null)
    {
        if (key is not null && closedReads.GetValueOrDefault(key) == problem) return;
        var raised = new Raised(problem, key, retry, Sheet?.Id);
        // The same again leaves the one shown where it is: made anew under the pointer, its × would miss the click.
        if (Problems.Any(p => p.Problem == problem)) Problems = [.. Problems.Select(p => p.Problem == problem ? raised : p)];
        else Problems = [.. Problems.Where(p => key is null || p.Key != key).Append(raised).TakeLast(MostShown)];
    }

    /// <summary>The parts of the window that could not be drawn, each with what stopped it.</summary>
    private readonly HashSet<(string Part, Type Why)> undrawn = [];

    /// <summary>A part of the window could not be drawn, and the rest goes on. It is drawn again with every change, so the same is told once. Whether it is new.</summary>
    public bool CouldNotDraw(string part, Exception why)
    {
        if (!undrawn.Add((part, why.GetType()))) return false;
        Fail(new Problem(L.Text("窗口里有一处没能显示"), L.Text("别的地方照常能用。换一页再回来，还是这样的话，把详细信息反馈给我们。"), $"{part}\n{why}") { Owner = Problem.Party.Janus }, $"draw {part}");
        return true;
    }

    /// <summary>It was drawn after all.</summary>
    public void Drew(string part)
    {
        if (undrawn.RemoveWhere(u => u.Part == part) > 0) ReadWorked($"draw {part}");
    }

    /// <summary>A sheet closed: what was done in it and failed goes with it; a read that failed meanwhile shows in the window.</summary>
    private void SheetLeft()
    {
        if (Problems.Any(p => p.Sheet is not null)) Problems = [.. Problems.Where(p => p.Sheet is null || p.Key is not null).Select(p => p with { Sheet = null })];
    }

    /// <summary>The sheet's work goes on: what it said went wrong before is past.</summary>
    public void ClearSheetProblems() => Drop(p => p.Sheet is not null && p.Key is null);

    /// <summary>What the person asked for was done after all: that it failed before, shown as <paramref name="context"/>, is past.</summary>
    internal void Done(string context) => Drop(p => p.Key is null && p.Problem.Context == context);

    /// <summary>What reached nobody before, shown as <paramref name="context"/>, did now. One the server refused stays: it can be of another thing than was done now.</summary>
    private void Reached(string? context) => Drop(p => p.Key is null && p.Problem.Context == context && p.Problem.From == Problem.Origin.Unreachable);

    /// <summary>The person closed it.</summary>
    public void Dismiss(Raised raised)
    {
        if (raised.Key is { } key) closedReads[key] = raised.Problem;
        Drop(r => r == raised);
    }

    private void ReadWorked(string key)
    {
        closedReads.Remove(key);
        Drop(r => r.Key == key);
    }

    private void Drop(Func<Raised, bool> which)
    {
        if (Problems.Any(which)) Problems = [.. Problems.Where(p => !which(p))];
    }
}
