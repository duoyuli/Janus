using Janus.Base;
using Janus.Wire;

namespace Janus.State;

/// <summary>A digital employee's versions: as listed, and the one opened. Every word is the server's.</summary>
/// <param name="of">Whose they are.</param>
public sealed class EmployeeHistory(string of, Json at) : Observable
{
    public string Of { get; } = of;

    /// <summary>The record the versions were read for.</summary>
    internal Json At { get; set; } = at;

    /// <summary>They show in place of the form.</summary>
    public bool Showing { get; internal set => Set(ref field, value); }

    /// <summary>`GET /api/employees/{id}/history`: newest first.</summary>
    public Loadable<Json> List { get; internal set => Set(ref field, value); } = new Loadable<Json>.Idle();

    /// <summary>The version opened; none while the list shows.</summary>
    public int? Opened { get; internal set => Set(ref field, value); }

    /// <summary>What it changed from the one before.</summary>
    public Loadable<Json> Revision { get; internal set => Set(ref field, value); } = new Loadable<Json>.Idle();

    /// <summary>What the version it is at now is called; null until it was read.</summary>
    public string? Now => List.Value?["versions"][0]["title"].String;

    /// <summary>The version opened, once read, when it is not the current one: what 「恢复到这一版」 puts back.</summary>
    public int? Restorable => Opened is { } opened && Revision.Value is { } r && r["current"].Bool != true ? opened : null;
}

public sealed partial class EmployeesStore
{
    /// <summary>The versions of the one on screen.</summary>
    public EmployeeHistory? History { get; private set => Set(ref field, value); }

    /// <summary>Employee <paramref name="id"/> came on screen: their versions, for the one they are at.</summary>
    public Task OpenHistory(string id)
    {
        if (History?.Of == id || root.Employee(id) is not { } employee) return Task.CompletedTask;
        return LoadHistory(History = new(id, employee.Json));
    }

    public Task LoadHistory(EmployeeHistory history) =>
        root.Load("employees.history " + history.Of, $"/api/employees/{Api.Q(history.Of)}/history", L.Text("读取历史版本失败"), () => history.List, l => history.List = l, j => j);

    /// <summary>Show the versions in place of the form, or the form again.</summary>
    public void ShowHistory(EmployeeHistory history, bool shown)
    {
        OpenVersion(history, null);
        history.Showing = shown;
    }

    public void OpenVersion(EmployeeHistory history, int? version)
    {
        (history.Opened, history.Revision) = (version, new Loadable<Json>.Idle());
        if (version is not null) _ = LoadVersion(history);
    }

    public Task LoadVersion(EmployeeHistory history)
    {
        if (history.Opened is not { } version) return Task.CompletedTask;
        return root.Load($"employees.version {history.Of}", $"/api/employees/{Api.Q(history.Of)}/history/{version}", L.Text("读取历史版本失败"), () => history.Revision,
            r => { if (history.Opened == version) history.Revision = r; }, j => j);
    }

    /// <summary>Put <paramref name="version"/> back, once what was written in the form may go: it is saved as a new version, and the form shows it.</summary>
    public async Task Restore(EmployeeHistory history, int version)
    {
        if (Unsaved(history.Of) && !await root.MayDiscard()) return;
        if (await root.Mutate(a => a.Post($"/api/employees/{Api.Q(history.Of)}/history/{version}/restore", Json.Of([])), L.Text("恢复历史版本失败"), root.LoadSetup) is null) return;
        ShowHistory(history, shown: false);
        if (edits.TryGetValue(history.Of, out var edit)) edit.Settle(root.Employee(history.Of)?.Json);
        root.Show(L.Text($"已恢复到第 {version} 版"));
    }
}
