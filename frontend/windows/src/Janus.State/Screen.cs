using Janus.Base;

namespace Janus.State;

/// <summary>Where the main window is.</summary>
public abstract record Screen
{
    private Screen() { }

    /// <summary>Say what to do, and who does it: in a project, in none, or in whichever is picked there.</summary>
    public sealed record Start(StartPlace Place) : Screen;
    /// <summary>What everything waits on the person for.</summary>
    public sealed record Inbox : Screen;
    /// <summary>The steward, apart from the projects.</summary>
    public sealed record Steward : Screen;
    public sealed record Project(string Id) : Screen;
    public sealed record Loops(string ProjectId) : Screen;
    public sealed record Memory(string ProjectId) : Screen;
    /// <summary>A task, or a chat, a Loop's session or a consolidation.</summary>
    public sealed record Record(string Id, Owner Owner) : Screen;
}

/// <summary>Where what is started goes: <paramref name="ProjectId"/>, no project (<paramref name="Loose"/>), or whichever the person picks there.</summary>
public sealed record StartPlace(string? ProjectId, bool Loose = false)
{
    public static readonly StartPlace Anywhere = new((string?)null);
    public static readonly StartPlace InNone = new(null, true);
}
