namespace Janus.Base;

/// <summary>What a page reads from the service, as far as it is: not asked for, on its way, there, or why it did not come.</summary>
public abstract record Loadable<T> where T : class
{
    private Loadable() { }

    public sealed record Idle : Loadable<T>;
    public sealed record Loading : Loadable<T>;
    public sealed record Loaded(T Of) : Loadable<T>;
    public sealed record Failed(Problem Why) : Loadable<T>;

    public T? Value => (this as Loaded)?.Of;
    public Problem? Problem => (this as Failed)?.Why;
    /// <summary>Asked for at least once: what the global stream reads again.</summary>
    public bool Asked => this is not Idle;
}
