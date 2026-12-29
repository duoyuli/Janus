using Janus.Base;
using Janus.Design;
using Janus.State;
using Janus.Wire;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Avatar = Janus.People.Avatar;

namespace Janus.Employees;

/// <summary>The digital employee chosen: who they are and how much they do, then the form, or their versions in its place. An archived one only says so, and can come back.</summary>
internal sealed partial class EmployeeDetail : View
{
    private readonly AppStore root;
    private readonly EmployeesStore store;
    private readonly string id;
    private readonly EmployeeHistory history;
    private readonly KeyedPanel parts = new() { Spacing = 16 };

    public EmployeeDetail(AppStore root, EmployeesStore store, string id)
    {
        (this.root, this.store, this.id) = (root, store, id);
        _ = store.OpenHistory(id);
        history = store.History!;
        Content = parts;
        Watch(root, Draw, nameof(AppStore.Setup));
        Watch(store, Draw, nameof(EmployeesStore.Stats));
        Watch(history, Draw, nameof(EmployeeHistory.Showing), nameof(EmployeeHistory.List));
    }

    private void Draw()
    {
        // Deleted: the page goes on to another.
        if (root.Employee(id) is not { } e) return;
        var done = store.Stats[id]["line"].Str;
        Many<Preset> presets = [.. e.Presets.Select(root.Preset).OfType<Preset>()];
        parts.Show([
            new("head", (e.Json, history.Now, history.Showing), () => Head(e)),
            .. history.Showing ? [new Keyed("history", null, () => new HistoryView(root, store, history))]
                : e.Archived ? [new Keyed("archived", null, () => Parts.Intro(L.Text("归档后不再出现在选人的名单里，做过的事和历史版本都在，随时能恢复。")))]
                : new Keyed[] { new("facts", (e.Json, done, presets), () => Facts(e, done, presets)), new("form", null, () => new EmployeeForm(root, store, store.Edit(e), other => root.SettingsEmployee = other)) },
        ]);
    }

    private Grid Head(Employee e)
    {
        // Every save kept a version: what each changed, and putting one back.
        var versions = Parts.Line(0, history.Now is { } now ? Parts.Text(L.Text($"{now}，"), Face.Note, Theme.Faint) : null,
            Parts.Link(history.Showing ? L.Text("返回编辑") : L.Text("历史版本"), () => store.ShowHistory(history, !history.Showing)));
        if (history.Now is null) versions.Margin = new(-4, 0, 0, 0);
        var name = Parts.Heading(Parts.Text(e.Name, Face.PaneTitle));
        var words = Parts.Column(2, name, versions);
        words.VerticalAlignment = VerticalAlignment.Center;
        List<UIElement> acts = [];
        if (e.Archived) acts.Add(Parts.Primary(L.Text("恢复"), () => _ = store.Archive(id, away: false)));
        else
        {
            if (root.StartsWork is { } starts)
            {
                var chat = Parts.Plain(L.Text("试聊"), () => _ = starts.Chat(new(One.Kind.Employee, id)));
                chat.IsEnabled = e.Unavailable is null;
                ToolTipService.SetToolTip(chat, L.Text($"和 {e.Name} 开一个对话试试"));
                acts.Add(chat);
            }
            if (!e.Fixed)
            {
                var archive = Parts.Plain(L.Text("归档"), () => _ = store.Archive(id, away: true));
                ToolTipService.SetToolTip(archive, L.Text("不再出现在选人的名单里，随时能恢复"));
                acts.Add(archive);
            }
        }
        acts.Add(Menus.More(L.Text($"{e.Name} 的更多操作"), () => EmployeeMenu.Items(root, store, e)));
        var trail = Parts.Line(8, [.. acts]);
        trail.VerticalAlignment = VerticalAlignment.Center;
        var head = Parts.Row(14, 1, e.Archived ? new Avatar(root, e.Person, 48) { Opacity = 0.6 } : new EditedFace(root, store, store.Edit(e), 48), words, trail);
        head.Background = Theme.Clear;
        return Menus.On(head, () => EmployeeMenu.Items(root, store, e));
    }

    private Grid Facts(Employee e, string done, Many<Preset> presets)
    {
        UIElement inPresets = Parts.Text(L.Text("没有"));
        if (presets.Count > 0)
        {
            var links = new Flow { Across = 8, Margin = new(-4, 0, 0, 0) };
            foreach (var p in presets) links.Children.Add(Parts.Link(p.Name, () => root.Show(PresetSheet.Of(p))));
            inPresets = links;
        }
        return Parts.Facts(
            (L.Text("用量"), Parts.Text(e.Usage, wrap: true)),
            // How its subtasks went lately, once it did any.
            (L.Text("子任务"), done.Length == 0 ? null : Parts.Text(done, wrap: true)),
            (L.Text("在哪些预设"), inPresets),
            (L.Text("现在"), e.Unavailable is { } why ? Parts.Text(why, color: Theme.You, wrap: true) : null));
    }
}
