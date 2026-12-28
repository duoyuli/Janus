using Janus.Base;
using Janus.Design;
using Janus.People;
using Janus.State;
using Janus.Wire;

namespace Janus.Overview;

/// <summary>A project's settings: its name and folder, who its work goes to and who keeps its memory, and what everyone working in it is given.</summary>
public sealed partial class ProjectSettings : SheetFrame
{
    private readonly ProjectDraft draft;
    private readonly TextField context;

    public ProjectSettings(AppStore store, Project project) : this(store, new ProjectDraft(store, project)) { }

    private ProjectSettings(AppStore store, ProjectDraft draft) : base(store, L.Text("项目设置"), L.Text("保存"), async () => { if (await draft.Save()) store.CloseSheet(); }, width: 620)
    {
        this.draft = draft;
        var project = draft.Project;
        var folder = new FolderField(store, L.Text("文件夹"), project.Path);
        folder.Changed += () => Put(() => (draft.Path, draft.Folder) = (folder.Path, folder.Found));
        context = new(L.Text("共享资料"), project.SharedContext, text => Put(() => draft.SharedContext = text), L.Text("写给每个人看的背景：产品是什么、有哪些约定。"), lines: 96);
        Form = Parts.Column(18,
            Parts.FormField(L.Text("名字"), new TextField(L.Text("名字"), project.Name, text => Put(() => draft.Name = text))),
            Parts.FormField(L.Text("文件夹"), folder, L.Text("换了以后，值班和新的事都在新文件夹里做。")),
            Parts.FormField(L.Text("默认交给谁"), new WhoField(store, L.Text("默认交给谁"), draft.Who, who => Put(() => draft.Who = who))),
            Parts.FormField(L.Text("共享资料"), context, L.Text($"在这里做事的每个人开工时都会读到。最多 {store.SharedContextLimit} 字。")),
            Parts.FormField(L.Text("谁来整理项目记忆"), new WhoField(store, L.Text("谁来整理项目记忆"), draft.Keeper, who => Put(() => draft.Keeper = who),
                teams: false, none: new(L.Text("跟着默认交给的人"), L.Text("团队时是负责人")))),
            Parts.Column(0,
                Turned(L.Text("带上「关于你」"), L.Text("你做事的方式和偏好，来自管家的 Wiki"), draft.AboutYou, on => draft.AboutYou = on),
                Turned(L.Text("整理记忆时读提交记录"), L.Text("把仓库里新的提交也读一遍，记下值得留的"), draft.ReadCommits, on => draft.ReadCommits = on)));
        Remove(L.Text("删除项目…"), async () => { if (await store.Delete(project)) store.CloseSheet(); });
        Put(() => { });
    }

    private Microsoft.UI.Xaml.Controls.Border Turned(string title, string detail, bool on, Action<bool> turned) =>
        Parts.Setting(title, detail, new Switch(title, on, now => Put(() => turned(now))));

    /// <summary>Change the draft, and what of the sheet goes by it.</summary>
    private void Put(Action change)
    {
        change();
        (Dirty, Blocked, context.Invalid) = (draft.Dirty, draft.Blocked, draft.TooLong);
    }
}

/// <summary>What everyone working in a project is given to read first, in a sheet of its own: from the project's page, or with a line of its memory added.</summary>
public sealed partial class SharedContextEditor : SheetFrame
{
    private sealed class Written(string text)
    {
        public string Text { get; set; } = text;
    }

    public SharedContextEditor(AppStore store, SharedContextSheet sheet) : this(store, sheet, new Written(sheet.Text)) { }

    private SharedContextEditor(AppStore store, SharedContextSheet sheet, Written draft) : base(store, L.Text("共享资料"), L.Text("保存"),
        async () => { if (await store.ChangeProject(sheet.Project, "sharedContext", draft.Text)) store.CloseSheet(); },
        L.Text($"产品是什么、有哪些约定、重要文件在哪。在 {store.Project(sheet.Project)?.Name ?? ""} 里做事的每个人开工时都会读到。"), width: 620)
    {
        var project = store.Project(sheet.Project);
        var count = Parts.Text("", Face.MonoText, Theme.Faint);
        count.HorizontalAlignment = Microsoft.UI.Xaml.HorizontalAlignment.Right;
        TextField? field = null;
        void Lay()
        {
            var length = store.SharedContextLength(draft.Text, project);
            (count.Text, count.Foreground) = ($"{length.Count} / {store.SharedContextLimit}", length.Long ? Theme.Del : Theme.Faint);
            if (field is not null) field.Invalid = length.Long;
            Dirty = draft.Text != project?.SharedContext;
            Blocked = !length.Savable ? L.Text($"共享资料最多 {store.SharedContextLimit} 字") : Dirty ? null : L.Text("还没有改动");
        }
        field = new(L.Text("共享资料"), draft.Text, text =>
        {
            draft.Text = text;
            Lay();
        }, L.Text("写给每个人看的背景：产品是什么、有哪些约定。"), lines: 240);
        Form = Parts.Column(8, field, count);
        Lay();
    }
}
