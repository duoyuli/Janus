using Janus.Base;
using Janus.Design;
using Janus.State;
using Janus.Wire;
using Microsoft.UI.Xaml.Controls;

namespace Janus.Overview;

/// <summary>What can be done to a project from anywhere.</summary>
public static class ProjectMenu
{
    public static IEnumerable<MenuFlyoutItemBase> Of(AppStores stores, Project project)
    {
        var (store, mover) = (stores.Root, stores.Mover);
        return
        [
            Menus.Item(L.Text("项目设置…"), () => store.Show(new ProjectSheet(project))),
            Menus.Item(L.Text("项目记忆"), () => store.Open(new Screen.Memory(project.Id))),
            Menus.Item(L.Text("在文件资源管理器中显示"), () => store.Services.Effects.Reveal(project.Path)),
            CopyPath(store, project.Path),
            new MenuFlyoutSeparator(),
            Menus.Item(L.Text("上移"), () => mover.By(project.Id, -1), enabled: mover.MayMove(project.Id, -1)),
            Menus.Item(L.Text("下移"), () => mover.By(project.Id, 1), enabled: mover.MayMove(project.Id, 1)),
            new MenuFlyoutSeparator(),
            Menus.Item(L.Text("删除项目…"), () => _ = store.Delete(project), destroys: true),
        ];
    }

    /// <summary>The whole of the folder's path, also where the page cuts it short.</summary>
    public static MenuFlyoutItem CopyPath(AppStore store, string path) => Menus.Item(L.Text("复制路径"), () => store.Copy(Format.Path(path)));
}
