using Janus.Base;

namespace Janus.Wire;

/// <summary>A notice of the server's global stream (`GET /api/stream`): what changed, with what the server said of it.</summary>
public abstract record StreamNotice
{
    private StreamNotice() { }

    /// <summary>A record made, deleted, given another status or title, or out of the server's memory; <paramref name="Loop"/> dispatched it, if one did.</summary>
    public sealed record Run(string Id, string? Loop = null) : StreamNotice;
    /// <summary>A new event of a record.</summary>
    public sealed record Event(string RecordId, Json Content) : StreamNotice;
    /// <summary>Agent <paramref name="Id"/> moved on: its check or its login.</summary>
    public sealed record Agent(string Id) : StreamNotice;
    /// <summary>A project's memory changed.</summary>
    public sealed record Memory(string Project) : StreamNotice;
    /// <summary>One of the other things the app shows changed, by whichever client.</summary>
    public sealed record Thing(Things What) : StreamNotice;

    public enum Things { Loop, Library, Employees, Projects, Presets, Runtimes, Inbox, Steward, TimeZone }

    /// <summary>The notice <paramref name="item"/> is; null for one this app does not know.</summary>
    public static StreamNotice? Of(StreamItem item) => item.Name switch
    {
        "run" => new Run(item.Content["run"].Str, item.Content["loop"].String is { Length: > 0 } loop ? loop : null),
        "event" => new Event(item.Content["run"].Str, item.Content),
        "agents" => new Agent(item.Content["agent"].Str),
        "memory" => new Memory(item.Content["project"].Str),
        "loop" => new Thing(Things.Loop),
        "library" => new Thing(Things.Library),
        "employees" => new Thing(Things.Employees),
        "projects" => new Thing(Things.Projects),
        "presets" => new Thing(Things.Presets),
        "runtimes" => new Thing(Things.Runtimes),
        "inbox" => new Thing(Things.Inbox),
        "steward" => new Thing(Things.Steward),
        "timeZone" => new Thing(Things.TimeZone),
        _ => null,
    };
}
