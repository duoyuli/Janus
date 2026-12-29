using Janus.Base;
using Janus.Design;
using Janus.People;
using Janus.State;
using Janus.Wire;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Controls;

namespace Janus.Employees;

/// <summary>Everyone, to find by name or by what they do: by group, those most at work lately first, the archived ones last. A group's own menu renames it, puts it on one Agent or writes it to files;
/// each person's has what can be done to them.</summary>
internal sealed partial class EmployeeList : View
{
    private readonly AppStore root;
    private readonly EmployeesStore store;
    private readonly KeyedPanel list = new();

    public EmployeeList(AppStore root, EmployeesStore store)
    {
        (this.root, this.store) = (root, store);
        var parts = new Segmented<EmployeesStore.Part>(L.Text("看哪些人"),
            [(EmployeesStore.Part.All, L.Text("全部")), (EmployeesStore.Part.Idle, L.Text("闲着")), (EmployeesStore.Part.Spare, L.Text("没编队"))], store.Of, p => store.Of = p) { Margin = new(0, 8, 0, 0) };
        ToolTipService.SetToolTip(parts, L.Text("闲着：用过，但最近 30 天没有。没编队：不在任何团队预设里"));
        Content = Parts.Column(0, new TextField(L.Text("找人"), store.Query, q => store.Query = q, L.Text("找人：名字或职责")), parts, list);
        Watch(root, Draw, nameof(AppStore.Setup), nameof(AppStore.SettingsEmployee));
        Watch(store, Draw, nameof(EmployeesStore.Of), nameof(EmployeesStore.Query), nameof(EmployeesStore.Unsaved));
    }

    private void Draw()
    {
        var (sections, archived, shown) = (store.Sections, store.Archived, store.Shown?.Id);
        List<Keyed> rows = [];
        foreach (var (group, members) in sections)
        {
            rows.Add(new($"group {group}", Agents, () => Heading(AppStore.GroupTitle(group), Menus.More(L.Text($"{AppStore.GroupTitle(group)} 的整组操作"), () => GroupMenu(group)))));
            rows.AddRange(members.Select(e => Row(e, shown)));
        }
        if (archived.Count > 0) rows.Add(new("archived", null, () => Heading(L.Text("已归档"), null)));
        rows.AddRange(archived.Select(e => Row(e, shown)));
        if (rows.Count == 0) rows.Add(new("nobody", null, () => Parts.Empty(L.Text("没有这样的人。"))));
        list.Show(rows);
    }

    private Many<(string Id, string Name)> Agents => [.. (root.Setup?.Agents ?? []).Select(a => (a["id"].Str, a["name"].Str))];

    private static Grid Heading(string title, UIElement? trail)
    {
        var line = Parts.Row(4, 0, Parts.Heading(Parts.Text(title, Face.Note, Theme.Faint)), trail);
        (line.MinHeight, line.Margin) = (28, new(0, 8, 0, 0));
        return line;
    }

    private Keyed Row(Employee e, string? shown)
    {
        var (on, unsaved) = (e.Id == shown, store.Unsaved(e.Id));
        return new(e.Id, (e.Json, on, unsaved, root.StartsWork is null), () =>
        {
            var name = Parts.Text(e.Name, color: e.Archived ? Theme.Faint : null);
            var under = unsaved ? Parts.Text(L.Text("没保存"), Face.Note, Theme.You) : e.Archived || e.LastUsed.Length == 0 ? null : Parts.Text(e.LastUsed, Face.Note, Theme.Faint);
            var words = Parts.Column(0, name, under);
            words.VerticalAlignment = VerticalAlignment.Center;
            var line = Parts.Row(10, 1, new Avatar(root, e.Person, 24) { Opacity = e.Archived ? 0.5 : 1 }, words, e.Lead && !e.Archived ? Parts.Tag(L.Text("负责人")) : null);
            line.Padding = new(9, 6, 4, 6);
            var button = Parts.Bare(line, e.Name, () => root.SettingsEmployee = e.Id);
            button.HorizontalAlignment = HorizontalAlignment.Stretch;
            if (on) AutomationProperties.SetItemStatus(button, L.Text("已选中"));
            if (e.Duty.Length > 0) ToolTipService.SetToolTip(button, e.Duty);
            var row = Menus.Row(button, L.Text($"{e.Name} 的更多操作"), () => EmployeeMenu.Items(root, store, e));
            // The ground goes a little past the face and the words, which stay on the page's line.
            (row.CornerRadius, row.Margin, row.Background) = (Radius.Control, new(-9, 0, 0, 0), on ? Theme.Up2 : Theme.Clear);
            return row;
        });
    }

    private IEnumerable<MenuFlyoutItemBase> GroupMenu(string group)
    {
        var bind = new MenuFlyoutSubItem { Text = L.Text("整组改用 Agent"), IsEnabled = Agents.Count > 0 };
        foreach (var (id, name) in Agents) bind.Items.Add(Menus.Item(name, () => _ = store.BindGroup(group, id)));
        yield return bind;
        if (group.Length == 0) yield break;
        if (root.Setup?.Groups.Any(g => g.Name == group && g.Fixed) != true) yield return Menus.Item(L.Text("重命名…"), () => root.Show(new GroupSheet(new(group))));
        yield return Menus.Item(L.Text("导出为文件…"), () => _ = store.ExportGroup(group));
    }
}

/// <summary>What can be done to a digital employee: its row's 「…」 and right click, and the same over its page.</summary>
internal static class EmployeeMenu
{
    public static IEnumerable<MenuFlyoutItemBase> Items(AppStore root, EmployeesStore store, Employee e)
    {
        if (e.Archived) yield return Menus.Item(L.Text("恢复"), () => _ = store.Archive(e.Id, away: false));
        else
        {
            if (root.StartsWork is { } starts) yield return Menus.Item(L.Text("试聊"), () => _ = starts.Chat(new(One.Kind.Employee, e.Id)), enabled: e.Unavailable is null);
            if (!e.Fixed) yield return Menus.Item(L.Text("归档"), () => _ = store.Archive(e.Id, away: true));
        }
        yield return Menus.Item(L.Text("导出为文件…"), () => _ = store.Export(e));
        if (e.Fixed) yield break;
        yield return new MenuFlyoutSeparator();
        yield return Menus.Item(L.Text("删除…"), () => _ = store.Remove(e.Id), destroys: true);
    }
}
