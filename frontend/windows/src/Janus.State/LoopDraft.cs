using Janus.Base;
using Janus.Wire;

namespace Janus.State;

/// <summary>A Loop while its form is open.</summary>
public sealed record LoopDraft
{
    public string Name { get; init; } = "";
    public string Prompt { get; init; } = "";
    /// <summary>When it looks.</summary>
    public ScheduleDraft When { get; init; } = new();

    public static LoopDraft Of(Loop loop) => new() { Name = loop.Name, Prompt = loop.Prompt, When = ScheduleDraft.Of(loop.Cron, loop.Shape) };

    /// <summary>What saving it sends (`LoopInput`).</summary>
    public Json Body => Json.Of(("name", Name), ("prompt", Prompt), ("schedule", When.Schedule is { } cron ? Json.Of(("cron", cron)) : Json.Null));

    /// <summary>What is still to fill in; null when only the schedule is left to check.</summary>
    public string? Missing => string.IsNullOrWhiteSpace(Prompt) ? L.Text("先写看什么") : null;
}
