using Janus.Base;

namespace Janus.Wire;

/// <summary>What a chat's agent runs in the background now (`backend/crates/janus-view/src/background.rs`).</summary>
/// <param name="Title">How many there are, as the server words it.</param>
public sealed record Background(string Title, Many<Background.Command> Commands)
{
    /// <param name="Since">Since when it runs (ms).</param>
    /// <param name="CanStop">Its agent can stop this one and leave the others.</param>
    public sealed record Command(string Id, string Text, double Since, bool CanStop);

    /// <summary>Null while nothing runs there.</summary>
    public static Background? Of(Json j) => j.IsNull ? null
        : new(j["title"].Str, [.. j["commands"].Array.Select(c => new Command(c["id"].Str, c["command"].Str, c["since"].Double ?? 0, c["canStop"].Truthy))]);
}
