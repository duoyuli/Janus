using Janus.Base;
using Janus.Wire;

namespace Janus.State;

/// <summary>The review of a run's latest delivery: what the person opened of it, while the record is open.</summary>
public sealed class DeliveryReview(Asks asks) : Observable
{
    private bool acting;

    public Asks Asks { get; } = asks;
    public IRecord Record => Asks.Record;

    public Delivery? Delivery { get; private set => Set(ref field, value); }

    /// <summary>One folded to its line is opened to read.</summary>
    public bool Open { get; set => Set(ref field, value); }
    /// <summary>A report that stands for the conclusion is shown whole.</summary>
    public bool ReportOpen { get; set => Set(ref field, value); }

    /// <summary>The page shows what <paramref name="delivery"/> says now.</summary>
    public void Show(Delivery? delivery) => Delivery = delivery;

    /// <summary>The project what the lead suggests for its shared context goes to; null once it is gone.</summary>
    public Project? Place => Record.Project is { } at ? Record.Root.Project(at.Id) : null;

    /// <summary>Open the project's shared context with what the lead suggests at its end: nothing is written until the person saves there.</summary>
    public Task TakeSuggestions() => Place is { } project && Delivery is { } d ? Record.Root.EditSharedContext(project.Id, [.. d.Suggestions]) : Task.CompletedTask;

    /// <summary>The team was put together for this once, and is none of those kept: it can be, for the next task.</summary>
    public Crew? ToKeep => Record.CrewNow is { Sessions: > 1 } crew && Record.Root.Setup?.Presets.Any(p => p.Crew.Same(crew)) == false ? crew : null;

    public void Keep()
    {
        if (ToKeep is { } crew) Record.Root.Show(new PresetSheet("", "", crew));
    }

    /// <summary>The lead goes on with what the person asked.</summary>
    public Task HandBack() => Act("handBack");
    /// <summary>What the turn got done is the delivery.</summary>
    public Task Finish() => Act("finish");

    /// <summary>Once, however often it is clicked.</summary>
    private async Task Act(string type)
    {
        if (acting) return;
        acting = true;
        try { await Record.Act(Json.Of(("type", type), ("subtask", ""), ("member", Reviews.Lead))); }
        finally { acting = false; }
    }
}
