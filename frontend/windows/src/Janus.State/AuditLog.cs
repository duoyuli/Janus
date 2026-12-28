using Janus.Base;
using Janus.Wire;

namespace Janus.State;

/// <summary>Everything that was recorded of a task, read once something shows it: a long task's log is megabytes. The page is drawn from these events.</summary>
public sealed class AuditLog(RecordModel run) : Observable
{
    /// <summary>Events listed at a time, the newest first.</summary>
    public const int Batch = 300;
    /// <summary>The category that leaves nothing out.</summary>
    public const string Everything = "all";

    private readonly List<RecordEvent> events = [];
    private bool reading;

    /// <summary>What the categories are called, in the order of their menu. Which one an event is in is the server's to say (`auditCategories` of `GET /api/meta`).</summary>
    public static IReadOnlyList<(string Id, string Name)> Categories =>
        [(Everything, L.Text("全部")), ("subtasks", L.Text("子任务")), ("critiques", L.Text("挑错")), ("messages", L.Text("消息")), ("outputs", L.Text("输出")), ("decisions", L.Text("决策")), ("progress", L.Text("进度与工具"))];

    /// <summary>It was read, and is kept up with from then on.</summary>
    public bool Loaded { get; private set => Set(ref field, value); }

    /// <summary>Why it could not be read.</summary>
    public Problem? Failure { get; private set => Set(ref field, value); }

    /// <summary>From the first on, without a gap.</summary>
    public IReadOnlyList<RecordEvent> Events => events;

    public AuditRules Rules { get; internal set => Set(ref field, value); } = AuditRules.None;

    /// <summary>The rules are listed though all of them hold.</summary>
    public bool RulesOpen { get; set => Set(ref field, value); }

    public string Category { get; set => Set(ref field, value); } = Everything;
    /// <summary>Only what is about this one; empty for all.</summary>
    public string Subtask { get; set => Set(ref field, value); } = "";
    /// <summary>Only what this one did or was sent; empty for all.</summary>
    public string Actor { get; set => Set(ref field, value); } = "";

    /// <summary>The event that is open.</summary>
    public int? Selected { get; set => Set(ref field, value); }

    /// <summary>How many of the newest are listed.</summary>
    public int Listed { get; private set => Set(ref field, value); } = Batch;

    public void Earlier() => Listed += Batch;

    /// <summary>The events the filters leave.</summary>
    public IReadOnlyList<RecordEvent> Rows
    {
        get
        {
            var categories = run.Root.Meta["auditCategories"];
            return [.. events.Where(e => (Category == Everything || (categories[e.Type].String ?? "subtasks") == Category)
                && (Subtask.Length == 0 || e.Subtask == Subtask || e.Data["target"].Str == Subtask)
                && (Actor.Length == 0 || e.Actor == Actor || e.To == Actor))];
        }
    }

    /// <summary>The place in <paramref name="rows"/> of the first one listed: the open one is, wherever it is.</summary>
    public int Start(IReadOnlyList<RecordEvent> rows)
    {
        var from = Math.Max(0, rows.Count - Listed);
        for (var i = 0; i < from; i++)
            if (rows[i].Seq == Selected) return i;
        return from;
    }

    /// <summary>Whoever did something or was sent it, in the order they came.</summary>
    public IReadOnlyList<string> Actors => [.. events.SelectMany(e => new[] { e.Actor, e.To ?? "" }).Where(a => a.Length > 0).Distinct()];

    /// <summary>Everything there is, or all about <paramref name="subtask"/>, with the event at <paramref name="at"/> open.</summary>
    internal void Turn(int? at, string subtask) => (Category, Subtask, Actor, Selected) = (Everything, subtask, "", at);

    /// <summary>Read what is not here yet, up to where the record is.</summary>
    public async Task Load()
    {
        if (reading) return;
        reading = true;
        Failure = null;
        try
        {
            // More may be recorded while it is read.
            while (!Loaded || Last < run.Last)
            {
                var more = (await run.Root.Api.Get(events.Count == 0 ? run.Path : $"{run.Path}?after={Last}", stop: run.Closed))["events"].Array.Select(e => new RecordEvent(e)).Where(e => e.Seq > Last).ToList();
                if (more.Count == 0) break;
                events.AddRange(more);
                Loaded = Last >= run.Last;
            }
            Loaded = true;
            Tell(nameof(Events));
        }
        catch (ApiException e) { Failure = Problem.Of(e) with { Context = L.Text("读取事件失败") }; }
        catch (OperationCanceledException) { /* The page is closed. */ }
        finally { reading = false; }
    }

    private int Last => events.Count == 0 ? 0 : events[^1].Seq;

    /// <summary>The next one was recorded. One of those before it may not be here: they are read.</summary>
    internal void Hear(RecordEvent next)
    {
        if (!Loaded || next.Seq <= Last) return;
        if (next.Seq != Last + 1)
        {
            _ = Load();
            return;
        }
        events.Add(next);
        Tell(nameof(Events));
    }

    /// <summary>The record was read again: some may have been missed.</summary>
    internal void CatchUp()
    {
        if (Loaded && Last < run.Last || Failure is not null) _ = Load();
    }
}
