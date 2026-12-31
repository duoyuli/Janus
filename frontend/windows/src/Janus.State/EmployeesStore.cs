using Janus.Base;
using Janus.Wire;

namespace Janus.State;

/// <summary>Settings › 数字员工和团队: the digital employees as they are listed and changed, their pictures, their history, who is archived, 招聘顾问's suggestions, whole groups at once. The server
/// does the work; what it changed is the root's setup, read again there.</summary>
// @project-doc docs/architecture/20261227-windows_app.md#layers
public sealed partial class EmployeesStore : Observable, IStreamListener
{
    private readonly AppStore root;
    private readonly Dictionary<string, EmployeeEdit> edits = [];

    public EmployeesStore(AppStore root)
    {
        this.root = root;
        root.Changed += property =>
        {
            if (property == nameof(AppStore.Setup)) Follow();
        };
    }

    // MARK: Changing one

    /// <summary>How long the draft rests before the server is asked about it.</summary>
    internal TimeSpan Rest { get; init; } = TimeSpan.FromMilliseconds(200);

    /// <summary>The changes to <paramref name="employee"/>, begun now if there are none yet.</summary>
    public EmployeeEdit Edit(Employee employee)
    {
        if (edits.TryGetValue(employee.Id, out var had)) return had;
        var edit = edits[employee.Id] = new(employee.Json);
        var dirty = false;
        edit.Changed += _ =>
        {
            if (edit.Dirty == dirty) return;
            dirty = edit.Dirty;
            Tell(nameof(Unsaved));
        };
        return edit;
    }

    /// <summary>Whether something of <paramref name="id"/> is changed and not saved.</summary>
    public bool Unsaved(string id) => edits.TryGetValue(id, out var edit) && edit.Dirty;

    /// <summary>The setup was read again: every change follows the record it was made to, and those to someone deleted go.</summary>
    private void Follow()
    {
        foreach (var (id, edit) in edits.ToList())
        {
            if (root.Employee(id) is { } now) edit.Follow(now.Json);
            else edits.Remove(id);
        }
        // The version on screen may be another now, saved here or changed by someone else.
        if (History is { } history && root.Employee(history.Of) is { } shown && shown.Json != history.At)
        {
            history.At = shown.Json;
            _ = LoadHistory(history);
        }
        if (Tidy.Asked) _ = LoadStats();
    }

    /// <summary>Ask the server about <paramref name="edit"/>'s draft once it rests, when what the answer depends on changed. An answer to one changed meanwhile is dropped.</summary>
    public async Task Judge(EmployeeEdit edit)
    {
        var draft = edit.Draft;
        var asks = (draft["agent"], draft["session"], draft["duty"], root.Agent(draft["agent"].Str)?["options"] ?? Json.Null);
        if (asks.Equals(edit.Asked)) return;
        edit.Asked = asks;
        await Task.Delay(Rest);
        if (!asks.Equals(edit.Asked)) return;
        try
        {
            var judged = await root.Api.Post("/api/employees/draft", edit.Draft);
            if (asks.Equals(edit.Asked)) edit.Judged = judged;
        }
        catch (ApiException)
        {
            // The form goes on without its word; the next change asks again.
            if (asks.Equals(edit.Asked)) edit.Asked = null;
        }
    }

    /// <summary>Save <paramref name="edit"/> with its picture. The employee's id, or null when it was refused.</summary>
    public async Task<string?> Save(EmployeeEdit edit)
    {
        if (edit.Saving) return null;
        edit.Saving = true;
        try
        {
            if (await root.Mutate(a => a.Post("/api/setup/employees", edit.Draft), then: root.LoadSetup) is not { } saved) return null;
            var id = saved["id"].Str;
            // The record has the rest from here on, whatever comes of the picture.
            var picture = edit.Picture;
            edit.Settle(root.Employee(id)?.Json ?? saved);
            if (picture is not null && await root.Mutate(a => a.Put($"/api/employees/{Api.Q(id)}/avatar", Json.Of(("data", Convert.ToBase64String(picture)))), then: root.LoadSetup) is null)
            {
                edit.Picture = picture;
                return null;
            }
            if (root.Employee(id) is { } now) edit.Follow(now.Json);
            root.Show(L.Text($"已保存数字员工 {saved["name"].Str}"));
            return id;
        }
        finally { edit.Saving = false; }
    }

    /// <summary>Take (<paramref name="adopt"/>) or decline the newer default text of a field the person edited on a default digital employee: taken, it takes the place of what is written there
    /// too.</summary>
    public async Task TakeSeed(EmployeeEdit edit, string field, bool adopt)
    {
        if (await root.Mutate(a => a.Post($"/api/employees/{Api.Q(edit.Id)}/seed", Json.Of(("field", field), ("adopt", adopt))), then: root.LoadSetup) is null) return;
        if (adopt) edit.Put(field, edit.Original[field]);
        root.Show(adopt ? L.Text("已采用新版") : L.Text("已保留你的版本"));
    }

    public Task CheckAgent(string id) => root.Mutate(a => a.Post($"/api/agents/{Api.Q(id)}/check", Json.Of([])), L.Text("没法开始检查"), root.LoadSetup);

    // MARK: Pictures

    /// <summary>The default faces a picture can be chosen from, by their hash, once the picker asked for them.</summary>
    public IReadOnlyList<(string Hash, byte[] Image)> Faces { get; private set => Set(ref field, value); } = [];

    /// <summary>Read the default faces, once: they come with the app. One that did not come through is asked for again with the rest next time.</summary>
    public async Task LoadFaces()
    {
        if (Faces.Count > 0) return;
        try
        {
            var hashes = (await root.Api.Get("/api/faces"))["faces"].Strings;
            var images = await Task.WhenAll(hashes.Select(h => root.Api.Data($"/api/faces/{Api.Q(h)}")));
            Faces = [.. hashes.Zip(images)];
        }
        catch (ApiException)
        {
            // An image file can still be chosen.
        }
    }

    // MARK: One of them

    /// <summary>Take employee <paramref name="id"/> out of use, or back. The server refuses one still in a preset, a project or a Loop, and says which.</summary>
    public async Task Archive(string id, bool away)
    {
        if (await root.Mutate(a => a.Post($"/api/employees/{Api.Q(id)}/{(away ? "archive" : "unarchive")}", Json.Of([])), then: root.LoadSetup) is null) return;
        var name = root.Employee(id)?.Name ?? "";
        root.Show(away ? L.Text($"{name}归档了，随时能恢复") : L.Text($"{name}回来了"));
    }

    /// <summary>Delete employee <paramref name="id"/>, once the person agrees. One still in use says where and what to do instead, in the server's words, before anything is asked: read again first, as
    /// a Loop made meanwhile sends no news of the setup. The page goes on to the next in the list when it showed the one deleted, and otherwise stays.</summary>
    public async Task Remove(string id)
    {
        await root.LoadSetup();
        if (root.Employee(id) is not { } employee) return;
        if (employee.InUse is { } why)
        {
            root.Fail(why);
            return;
        }
        if (Unsaved(id) && !await root.MayDiscard()) return;
        if (!await root.Services.Effects.Ask(new(L.Text($"删除「{employee.Name}」？"), L.Text("历史版本也会删掉，找不回来。只是不常用的话，归档就行。"), L.Text("删除")))) return;
        var (shown, next) = (Shown?.Id == id, Next(id));
        if (await root.Mutate(a => a.Delete($"/api/setup/employees/{Api.Q(id)}"), then: root.LoadSetup) is null) return;
        if (shown) root.SettingsEmployee = next;
        root.Show(L.Text($"已删除 {employee.Name}"));
    }

    // MARK: Files

    /// <summary>Write one digital employee as a file into a folder the person picks.</summary>
    public async Task Export(Employee employee)
    {
        if (await root.Services.Effects.PickFolder() is { } folder) await Export([employee], folder, Path.Combine(folder, $"{employee.Id}.md"));
    }

    /// <summary>Write a group's digital employees into a folder named after it, inside one the person picks.</summary>
    public async Task ExportGroup(string group)
    {
        if (await root.Services.Effects.PickFolder() is not { } into) return;
        // A group's name is the person's own, and Windows has names no folder may have.
        var folder = Path.Combine(into, FileNames.Safe(group));
        await Export([.. root.Employees.Where(e => e.Group == group)], folder, folder);
    }

    /// <summary>`&lt;id&gt;.md` for each, and `&lt;id&gt;.png` for a picture, in <paramref name="folder"/>, made when it is not there; File Explorer then shows <paramref name="written"/>.</summary>
    private async Task Export(IReadOnlyList<Employee> employees, string folder, string written)
    {
        try
        {
            Directory.CreateDirectory(folder);
            foreach (var employee in employees)
            {
                var path = $"/api/employees/{Api.Q(employee.Id)}";
                await File.WriteAllBytesAsync(Path.Combine(folder, $"{employee.Id}.md"), await root.Api.Data($"{path}/file"));
                if (employee.Avatar.Length > 0) await File.WriteAllBytesAsync(Path.Combine(folder, $"{employee.Id}.png"), await root.Api.Data($"{path}/avatar"));
            }
            root.Show(L.Text($"已导出 {employees.Count} 位数字员工到 {folder}"));
            root.Services.Effects.Reveal(written);
        }
        catch (Exception e) when (e is ApiException or IOException or UnauthorizedAccessException) { root.Fail(e, L.Text("导出失败")); }
    }

    // MARK: The stream

    async Task IStreamListener.Heard(IReadOnlyList<StreamNotice> notices)
    {
        if (notices.Any(n => n is StreamNotice.Thing { What: StreamNotice.Things.Employees }) && Tidy.Asked) await LoadTidy();
    }

    async Task IStreamListener.ReadAll()
    {
        if (Tidy.Asked) await LoadTidy();
    }
}
