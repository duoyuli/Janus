using Janus.Base;
using Janus.Design;
using Janus.People;
using Janus.Platform;
using Janus.State;
using Janus.Wire;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;

namespace Janus.Overview;

/// <summary>A task or a chat in a page's list: who does it, what it is, where it came from, how it stands. A click opens it, a right click says what else can be done.</summary>
public static class RecordLine
{
    /// <param name="project">Names its project too: a list across projects.</param>
    public static Keyed Of(AppStore store, RecordRow record, bool project = false)
    {
        var renamed = store.Renaming == (record.Id, AppStore.ListPlace.Page);
        return new("record " + record.Id, (record, project, renamed), () => renamed ? new Border { Child = Rename(store, record), Padding = new(0, 5, 0, 5) } : Line(store, record, project));
    }

    private static FrameworkElement Line(AppStore store, RecordRow record, bool project)
    {
        var from = record.From switch { Starter.Loop => L.Text("来自值班"), Starter.Steward => L.Text("来自管家"), Starter.Chat => L.Text("来自对话"), _ => null };
        var name = Parts.Column(1, Parts.Text(record.Title), project && record.ProjectName is { } of ? Parts.Text(of, Face.Note, Theme.Faint) : null);
        var time = Parts.Text(record.Time, record.Waiting > 0 ? Face.FineStrong : Face.Fine, record.Waiting > 0 ? Theme.You : Theme.Faint);
        (time.MinWidth, time.TextAlignment) = (64, TextAlignment.Right);
        var line = Lines.Line(Parts.People(record.People, record.AtWork || record.Waiting > 0), name,
            Parts.Line(12, from is null ? null : Parts.Text(from, Face.Note, Theme.Faint), new Avatars(store, record.People, 18, 4), time), record.Title, () => store.Open(new Screen.Record(record.Id, record.Owner)));
        if (record.Label.Text.Length > 0) ToolTipService.SetToolTip(line, record.Label.Text);
        return Menus.On(line, () => Menu(store, record, AppStore.ListPlace.Page));
    }

    /// <summary>The field its title is edited in, in place of its line.</summary>
    public static RenameField Rename(AppStore store, RecordRow record) => new(record.Title, store.KeepTitle,
        title => _ = store.Rename(record.Id, record.Owner, title), () => store.Renaming = null);

    /// <summary>What can be done to a task or a chat from a list.</summary>
    public static IEnumerable<MenuFlyoutItemBase> Menu(AppStore store, RecordRow record, AppStore.ListPlace list)
    {
        yield return Menus.Item(L.Text("重命名"), () => store.Renaming = (record.Id, list));
        if (record.Project is { } project && store.Project(project) is not null)
        {
            yield return Menus.Item(L.Text("在这个项目里新建"), () => store.Open(new Screen.Start(new(project))));
            if (store.ProjectHub is { } projectHub) yield return Menus.Item(projectHub.Talk, () => store.Talk(projectHub, project));
        }
        if (record.Folder.Length > 0) yield return Menus.Item(L.Text("在文件资源管理器中显示"), () => store.Services.Effects.Reveal(record.Folder));
        yield return new MenuFlyoutSeparator();
        yield return Menus.Item(L.Text("删除…"), () => _ = store.Delete(record), destroys: true);
    }
}
