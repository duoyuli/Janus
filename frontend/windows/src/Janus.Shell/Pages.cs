using Janus.Base;
using Janus.Design;
using Janus.State;
using Microsoft.UI.Xaml;

namespace Janus.Shell;

/// <summary>Which page shows for where the window is: the one place that knows them all. A feature's page is put here once it is made.</summary>
internal static class Pages
{
    public static UIElement? Of(AppStores stores) => stores.Root.ShowingSettings ? NotYet(L.Text("设置")) : stores.Root.Screen switch
    {
        Screen.Start => NotYet(L.Text("新建")),
        Screen.Inbox => NotYet(L.Text("收件箱")),
        Screen.Steward => NotYet(L.Text("管家")),
        Screen.Project(var id) => NotYet(stores.Root.Project(id)?.Name ?? L.Text("项目")),
        Screen.Loops => NotYet(L.Text("值班")),
        Screen.Memory => NotYet(L.Text("项目记忆")),
        Screen.Record(_, Owner.Run) => NotYet(L.Text("任务")),
        Screen.Record => NotYet(L.Text("对话")),
        _ => null,
    };

    /// <summary>A page the Mac app has and this one does not have yet.</summary>
    private static UIElement NotYet(string title)
    {
        var said = Parts.Column(8, Parts.Heading(Parts.Text(title, Face.PaneTitle)), Parts.Text(L.Text("Windows 版还没有这一页。"), color: Theme.Dim, wrap: true));
        (said.HorizontalAlignment, said.VerticalAlignment) = (HorizontalAlignment.Center, VerticalAlignment.Center);
        return said;
    }
}
