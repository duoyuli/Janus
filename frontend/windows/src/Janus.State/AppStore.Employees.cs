using Janus.Base;
using Janus.Wire;

namespace Janus.State;

/// <summary>The editor of a new digital employee.</summary>
public sealed record EmployeeSheet(EmployeeEdit Edit) : Sheet("employee");

/// <summary>The editor of a team kept to be used again: one saved, or a team to keep as a new one (<paramref name="PresetId"/> empty).</summary>
/// <param name="Saved">What the page it was opened from does with the preset, by its id, once it is saved.</param>
public sealed record PresetSheet(string PresetId, string Name, Crew Crew, Action<string>? Saved = null) : Sheet("preset")
{
    public static PresetSheet Of(Preset p) => new(p.Id, p.Name, p.Crew);
}

/// <summary>A preset as it is written in its editor.</summary>
public sealed class PresetDraft(AppStore root, PresetSheet of) : Observable
{
    public string Name { get; set => Set(ref field, value); } = of.Name;

    public CrewDraft Team { get; } = new(root, of.Crew, emptiable: true);

    public bool Dirty => Name != of.Name || Team.Crew != of.Crew;

    /// <summary>What is still to fill in; null when it can be saved.</summary>
    public string? Missing => string.IsNullOrWhiteSpace(Name) ? L.Text("先起个名字") : Team.Crew.Sessions < 2 ? L.Text("至少要有两个人") : Team.Crew.Lead is null ? L.Text("队伍里要有一位能当负责人的") : null;
}

/// <summary>Another name for a group of digital employees.</summary>
public sealed record GroupSheet(GroupName Name) : Sheet("group");

public sealed class GroupName(string group) : Observable
{
    public string Group { get; } = group;
    public string Now { get; set => Set(ref field, value); } = group;
    public bool Dirty => Now.Trim() != Group;
}

/// <summary>Settings › 数字员工和团队: which of it shows, and the ways to it from other pages.</summary>
public sealed partial class AppStore
{
    public enum PeoplePane { Employees, Presets }

    /// <summary>What that page shows: the digital employees, or the team presets.</summary>
    public PeoplePane SettingsPeople { get; set => Set(ref field, value); }

    /// <summary>The digital employee it shows; null for the first in the list.</summary>
    public string? SettingsEmployee { get; set => Set(ref field, value); }

    public Many<Employee> Employees => Known.Employees;
    public Many<Preset> Presets => Known.Presets;

    /// <summary>A group's name as the lists show it.</summary>
    public static string GroupTitle(string group) => group.Length == 0 ? L.Text("未分组") : group;

    public IEnumerable<Json> WorkingAgents => Known.Agents.Where(a => a["phase"].Str == "ok");

    /// <summary>The first Agent that works, for a new digital employee; empty when none does.</summary>
    private string WorkingAgent => WorkingAgents.FirstOrDefault()?["id"].Str ?? "";

    /// <summary>Show digital employee <paramref name="id"/> where it is changed.</summary>
    public void EditEmployee(string id) => _ = FromSheet(() =>
    {
        (SettingsPeople, SettingsEmployee) = (PeoplePane.Employees, id);
        OpenSettings(SettingsTab.Employees);
    });

    /// <param name="agent">The Agent it starts on; empty for the first that works.</param>
    public void NewEmployee(string agent = "")
    {
        SettingsPeople = PeoplePane.Employees;
        OpenSettings(SettingsTab.Employees);
        Show(new EmployeeSheet(new(Json.Of(("id", ""), ("name", L.Text("新数字员工")), ("duty", ""), ("group", ""), ("agent", agent.Length > 0 ? agent : WorkingAgent), ("model", ""), ("effort", ""), ("session", Json.Of([])),
            ("lead", false), ("prompt", ""), ("resources", Json.List([]))))));
    }

    public void OpenPresets() => _ = FromSheet(() =>
    {
        SettingsPeople = PeoplePane.Presets;
        OpenSettings(SettingsTab.Employees);
    });

    /// <summary>Save a team as a preset. Its id, or null when the server refused.</summary>
    public async Task<string?> SavePreset(string id, string name, Crew crew)
    {
        var body = (crew with { Preset = null }).Json.With("id", id).With("name", name);
        if (await Mutate(a => a.Post("/api/setup/presets", body), then: LoadSetup) is not { } saved) return null;
        Show(L.Text($"已保存「{name}」"));
        return saved["id"].Str;
    }

    /// <summary>Delete preset <paramref name="id"/>, once the person agrees to what becomes of what goes to it, as the server says. Whether it went.</summary>
    public async Task<bool> RemovePreset(string id)
    {
        if (Preset(id) is not { } preset) return false;
        if (!await Services.Effects.Ask(new(L.Text($"删除「{preset.Name}」？"), preset.DeleteNote, L.Text("删除")))) return false;
        if (await Mutate(a => a.Delete($"/api/setup/presets/{Api.Q(id)}"), then: LoadSetup) is null) return false;
        Show(L.Text($"已删除 {preset.Name}"));
        return true;
    }
}
