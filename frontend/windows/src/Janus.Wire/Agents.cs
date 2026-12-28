using Janus.Base;

namespace Janus.Wire;

/// <summary>Where an Agent stands for the person (`agents/mod.rs`, `AgentPhase`): signing in, then the check.</summary>
public enum AgentPhase { Unknown, LoggingIn, LoggedOut, Unchecked, Checking, Ok, Error }

/// <summary>Where one step of an Agent's check is (`checks[].state`).</summary>
public enum CheckStep { Pending, Running, Ok, Failed }

/// <summary>What `/api/runtimes/{id}/{action}` does with a runtime: install the newest (on a pinned one this resumes automatic updates), download the current version again, or switch to an
/// installed one and pin it.</summary>
public enum RuntimeAction { Install, Reinstall, Use }

/// <summary>What the pages read of an Agent and of a runtime as the service sends them (`GET /api/setup`, `GET /api/runtimes`); the words in them are the server's.</summary>
public static class AgentWire
{
    public static AgentPhase Phase(this Json agent) => agent["phase"].Str switch
    {
        "logging_in" => AgentPhase.LoggingIn,
        "logged_out" => AgentPhase.LoggedOut,
        "unchecked" => AgentPhase.Unchecked,
        "checking" => AgentPhase.Checking,
        "ok" => AgentPhase.Ok,
        "error" => AgentPhase.Error,
        _ => AgentPhase.Unknown,
    };

    /// <summary>The maker's own page to sign in on, while a sign-in waits there.</summary>
    public static Uri? LoginPage(this Json agent) => Uri.TryCreate(agent["loginLink"].Str, UriKind.Absolute, out var page) && page.Scheme == Uri.UriSchemeHttps ? page : null;

    /// <summary>The Agent says something of its account: that it ran out, or how much of it is used.</summary>
    public static bool HasQuota(this Json agent) => agent["outOfQuotaAt"].Double is not null || agent["quota"].Truthy;

    public static bool JobRuns(this Json runtime) => runtime["job"]["state"].Str == "running";

    /// <summary>The word after the version, if there is one. An automatic update the person already saw (<paramref name="seen"/>) is not said again.</summary>
    public static string? Word(this Json runtime, IReadOnlySet<string> seen) => runtime.State(seen) == "idle" ? null : runtime["line"]["word"].String;

    /// <summary>The state of its line (`CardState`), the same way.</summary>
    public static string State(this Json runtime, IReadOnlySet<string> seen)
    {
        var line = runtime["line"];
        return line["state"].Str == "autoUpdated" && seen.Contains(line["autoUpdated"]["key"].Str) ? "idle" : line["state"].Str;
    }
}
