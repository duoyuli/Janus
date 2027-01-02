using Janus.Base;
using Janus.Wire;

namespace Janus.State;

/// <summary>What the person does to the whole of it.</summary>
public sealed partial class RecordModel
{
    /// <summary>Put a temporary chat into <paramref name="project"/>: what was said and the files it wrote go along.</summary>
    public Task<bool> MoveTo(Project project) => Act(Json.Of(("type", "project"), ("project", project.Id)));

    /// <summary>The members still on it, the lead first.</summary>
    private IEnumerable<Json> Present
    {
        get
        {
            var left = View.Left;
            return members.Array.Where(m => !left.Contains(m["id"].Str)).OrderBy(m => !m["lead"].Truthy);
        }
    }

    public IReadOnlyList<Person> People => [.. Present.Select(m => Who(m["id"].Str))];

    /// <summary>Those on it as a team to add to or change: who each was made from, as many as work at once. An earlier moment's is not to be changed.</summary>
    public Crew? CrewNow
    {
        get
        {
            if (Replay is not null) return null;
            if (members.Array.Count == 0) return given is Wire.Who.Single(var alone) ? new(alone, [new(alone)]) : given is null ? null : root.CrewOf(given);
            var crew = Crew.Empty;
            foreach (var m in Present)
            {
                var employee = m["employee"].Str;
                // One moved to another Agent for want of quota is still who they were.
                var one = employee.Length > 0 ? new One(One.Kind.Employee, employee) : new One(One.Kind.Agent, m["ownAgent"].String ?? m["agent"].Str);
                if (m["lead"].Truthy) crew = crew with { Lead = one };
                crew = crew with
                {
                    Seats = crew.Has(one) ? [.. crew.Seats.Select(s => s.Who == one ? s with { Clones = s.Clones + 1 } : s)]
                        : [.. crew.Seats, new Seat(one, Job: employee.Length == 0 && !View.Chat ? m["duty"].Str : "")],
                };
            }
            return crew;
        }
    }

    /// <summary>Have <paramref name="crew"/> go on with it, with all that was said so far. A chat others join is a task from then on, under the same id.</summary>
    public async Task<bool> Bring(Crew crew)
    {
        var chat = Owner == Owner.Solo;
        if (!await Act(Json.Of(("type", "crew"), ("team", crew.Json)))) return false;
        if (chat) await root.BecameTask(Id);
        return true;
    }

    /// <summary>What was written in <paramref name="was"/> and not sent, messages and answers alike: the same record, opened as what it is now.</summary>
    internal void TakeDrafts(RecordModel was)
    {
        foreach (var talk in was.talks.Values.Where(t => !t.Empty)) (Talk(talk.Target).Draft, Talk(talk.Target).Images) = (talk.Draft, talk.Images);
        foreach (var (id, work) in was.works) works.TryAdd(id, work);
        Asks.TakeDrafts(was.Asks);
    }

    public Task Delete() => root.Delete(Id, Owner, View.Title, Project?.Name, View.May("delete") is { Ok: false } may ? may.Why : null);

    /// <summary>The task can be paused, or go on where it is.</summary>
    public bool MayTurn => View.May(View.Team.Paused ? "resume" : "pause").Ok;

    /// <summary>Pause the task, or have it go on.</summary>
    public Task<bool> TurnPause() => Act(Json.Of(("type", View.Team.Paused ? "resume" : "pause")));

    /// <summary>Stop the task, once the person said so.</summary>
    public async Task Stop()
    {
        if (await root.Services.Effects.Ask(new(L.Text("停止这个任务？"), L.Text("所有会话都会结束，已有改动保留。停了就不能再继续。"), L.Text("停止")))) await Act(Json.Of(("type", "cancel")));
    }

    /// <summary>The delivery to look over, on the clipboard as text.</summary>
    public void CopySummary()
    {
        if (View.Summary is { } summary) _ = root.Copy(summary, L.Text("已复制交付摘要"));
    }

    /// <summary>Send the result to <paramref name="target"/> from now on.</summary>
    public Task<bool> MergeInto(MergeTarget target) => target.Chosen ? Task.FromResult(true) : Act(target.Action);

    /// <summary>Its whole log, where the person says.</summary>
    public async Task Export()
    {
        if (await root.Services.Effects.PickSave($"janus-{Id}.jsonl") is not { } path) return;
        try
        {
            await File.WriteAllBytesAsync(path, await root.Api.Data($"{Path}/export"));
            root.Show(L.Text($"已导出 {System.IO.Path.GetFileName(path)}"));
        }
        catch (Exception e) when (e is ApiException or IOException or UnauthorizedAccessException) { root.Fail(e, L.Text("导出失败")); }
    }
}
