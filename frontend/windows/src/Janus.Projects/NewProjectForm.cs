using Janus.Base;
using Janus.Design;
using Janus.People;
using Janus.State;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;

namespace Janus.Projects;

/// <summary>A new project: a folder of this computer, a repository cloned into one, or an empty one made for it, and the Agent its work goes to unless said otherwise.</summary>
public sealed partial class NewProjectForm : SheetFrame
{
    private readonly AppStore store;
    private readonly NewProject made;
    private readonly KeyedPanel fields = new() { Spacing = 16 };
    private readonly AgentField agent;
    private readonly TextBlock found = Parts.Text("", Face.Note, Theme.Dim, wrap: true);

    public NewProjectForm(AppStore store) : this(store, new(store)) { }

    private NewProjectForm(AppStore store, NewProject made) : base(store, L.Text("新建项目"), L.Text("创建"), made.Save, L.Text("一个项目就是你电脑上的一个文件夹。"))
    {
        (this.store, this.made) = (store, made);
        var from = new Segmented<NewProject.Source>(L.Text("从哪里来"), [(NewProject.Source.Folder, L.Text("已有的文件夹")), (NewProject.Source.Git, L.Text("克隆 Git 仓库")), (NewProject.Source.Empty, L.Text("新建空文件夹"))],
            made.From, to => made.From = to);
        agent = new(store, L.Text("默认交给谁"), made.Who, to => made.Who = to);
        Form = Parts.Column(16, from, fields, Parts.FormField(L.Text("默认交给谁"), agent, L.Text("每次开始前都能换。")));
        Watch(made, Draw);
        // An Agent may pass its check while this is open.
        Watch(store, made.Default, nameof(AppStore.Setup));
    }

    private void Draw()
    {
        // The fields of one way in stay while they are typed in.
        fields.Show([new($"{made.From}", null, () => Fields(made.From))]);
        (found.Text, found.Foreground) = (made.Found is { } f && (!f.Exists || made.From == NewProject.Source.Folder) ? f.Text : "", made.Found is { Exists: false } ? Theme.You : Theme.Dim);
        found.Visibility = found.Text.Length > 0 ? Visibility.Visible : Visibility.Collapsed;
        agent.Agent = made.Who;
        Primary = made.From == NewProject.Source.Git ? L.Text("开始克隆") : L.Text("创建");
        Blocked = made.Missing;
        Dirty = made.Path.Length + made.Url.Length + made.Name.Length > 0;
    }

    private StackPanel Fields(NewProject.Source from)
    {
        if (found.Parent is Panel had) had.Children.Remove(found);
        return from switch
        {
            NewProject.Source.Git => Parts.Column(16,
                Parts.FormField(L.Text("仓库地址"), new TextField(L.Text("仓库地址"), made.Url, t => made.Url = t, "https://github.com/…"), L.Text("用你终端里已有的 Git 登录去克隆。")), Folder(L.Text("放在哪个文件夹下"), made.Into, t => made.Into = t)),
            NewProject.Source.Empty => Parts.Column(16,
                Parts.FormField(L.Text("名字"), new TextField(L.Text("名字"), made.Name, t => made.Name = t, L.Text("文件夹和项目都用这个名字"))), Folder(L.Text("放在哪个文件夹下"), made.Into, t => made.Into = t)),
            _ => Folder(L.Text("文件夹"), made.Path, t => made.Path = t),
        };
    }

    private StackPanel Folder(string label, string at, Action<string> typed)
    {
        var input = new TextField(label, at, typed, @"C:\code\…");
        var pick = Parts.Plain(L.Text("选择…"), async () =>
        {
            if (await store.Services.Effects.PickFolder() is not { } folder) return;
            input.Show(folder);
            typed(folder);
        });
        return Parts.Column(6, Parts.FormField(label, Parts.Row(8, 0, input, pick)), found);
    }
}
