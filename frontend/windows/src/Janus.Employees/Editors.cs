using Janus.Base;
using Janus.Design;
using Janus.People;
using Janus.State;

namespace Janus.Employees;

/// <summary>A new digital employee, over the settings: the same form, with 招聘顾问 offered for whoever does not know what to write.</summary>
public sealed partial class EmployeeEditor : SheetFrame
{
    public EmployeeEditor(AppStore root, EmployeesStore store, EmployeeEdit edit)
        : base(root, L.Text("新建数字员工"), L.Text("创建"), () => Create(root, store, edit), lead: new EditedFace(root, store, edit, 40), width: 640)
    {
        var form = new EmployeeForm(root, store, edit, other => _ = Leave(root, edit, () => root.SettingsEmployee = other));
        Form = Parts.Column(18, root.OffersRecruiter && root.Employee(AppStore.Recruiter) is { } recruiter ? Parts.Inset(Parts.Row(12, 1, new Avatar(root, recruiter.Person, 26),
            Parts.Text(L.Text("不知道怎么写职责和指令？和招聘顾问聊聊你要做的事，它帮你设计好，你确认后创建。"), Face.Note, Theme.Dim, wrap: true),
            Parts.Plain(L.Text("找招聘顾问"), () => _ = Leave(root, edit, () => _ = root.ChatWithRecruiter())))) : null, form);
        Watch(edit, () => (Dirty, Blocked) = (edit.Dirty, edit.Unnamed ? L.Text("先填写名称") : null));
    }

    private static async Task Create(AppStore root, EmployeesStore store, EmployeeEdit edit)
    {
        if (await store.Save(edit) is not { } id) return;
        root.SettingsEmployee = id;
        root.CloseSheet();
    }

    /// <summary>Go elsewhere, asking first if something was written.</summary>
    private static async Task Leave(AppStore root, EmployeeEdit edit, Action go)
    {
        if (edit.Dirty && !await root.MayDiscard()) return;
        root.CloseSheet();
        go();
    }
}

/// <summary>Another name for a group of digital employees.</summary>
public sealed partial class GroupEditor : SheetFrame
{
    public GroupEditor(AppStore root, EmployeesStore store, GroupName name) : base(root, L.Text("重命名分组"), L.Text("重命名"), async () =>
    {
        if (!name.Dirty || await store.RenameGroup(name.Group, name.Now.Trim())) root.CloseSheet();
    }, width: 420)
    {
        Form = Parts.FormField(L.Text("分组名"), new TextField(L.Text("分组名"), name.Now, now => name.Now = now));
        Watch(name, () => (Dirty, Blocked) = (name.Dirty, string.IsNullOrWhiteSpace(name.Now) ? L.Text("先起个名字") : null));
    }
}

/// <summary>A team kept to be used again: its name, who is in it and who leads.</summary>
public sealed partial class PresetEditor : SheetFrame
{
    public PresetEditor(AppStore root, PresetSheet sheet) : this(root, sheet, new(root, sheet)) { }

    private PresetEditor(AppStore root, PresetSheet sheet, PresetDraft draft)
        : base(root, sheet.PresetId.Length == 0 ? L.Text("新建预设") : L.Text("修改预设"), L.Text("保存"), () => Save(root, sheet, draft), width: 640)
    {
        var add = AddPeople.Button(root, L.Text("选人"), draft.Team);
        Form = Parts.Column(18,
            Parts.FormField(L.Text("名字"), new TextField(L.Text("名字"), sheet.Name, now => draft.Name = now, L.Text("比如：发布小队"))),
            Parts.Column(8, Parts.Row(8, 0, Parts.Heading(Parts.Text(L.Text("成员"), Face.Section)), add), new CrewRows(root, draft.Team)));
        if (sheet.PresetId.Length > 0)
            Remove(L.Text("删除预设…"), async () =>
            {
                if (await root.RemovePreset(sheet.PresetId)) root.CloseSheet();
            });
        bool? empty = null;
        void Say() => (Dirty, Blocked) = (draft.Dirty, draft.Missing);
        Watch(draft.Team, () =>
        {
            var none = draft.Team.Crew.Seats.Count == 0;
            if (none != empty) AddPeople.Call(add, none ? L.Text("选人") : L.Text("加人"));
            empty = none;
            Say();
        });
        Watch(draft, Say);
    }

    private static async Task Save(AppStore root, PresetSheet sheet, PresetDraft draft)
    {
        if (await root.SavePreset(sheet.PresetId, draft.Name, draft.Team.Crew) is not { } id) return;
        root.CloseSheet();
        sheet.Saved?.Invoke(id);
    }
}
