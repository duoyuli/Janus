using Janus.Base;

namespace Janus.State;

/// <summary>A problem shown until it is closed: what it was the read of (<paramref name="Key"/>; null for something the person asked for), and what its 「重试」 does.</summary>
public sealed record Raised(Problem Problem, string? Key, Func<Task>? Retry);

/// <summary>What went wrong, each shown with what to do until it is closed.</summary>
public sealed partial class AppStore
{
    private const int MostShown = 3;

    /// <summary>The reads whose failure the person closed, with what it said: the same failure stays away until that read works.</summary>
    private readonly Dictionary<string, Problem> closedReads = [];

    /// <summary>Newest last.</summary>
    public Many<Raised> Problems { get; private set => Set(ref field, value); } = [];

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
        var raised = new Raised(problem, key, retry);
        // The same again leaves the one shown where it is: made anew under the pointer, its × would miss the click.
        if (Problems.Any(p => p.Problem == problem)) Problems = [.. Problems.Select(p => p.Problem == problem ? raised : p)];
        else Problems = [.. Problems.Where(p => key is null || p.Key != key).Append(raised).TakeLast(MostShown)];
    }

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
