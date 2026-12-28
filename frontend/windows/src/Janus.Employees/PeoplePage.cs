using Janus.Base;
using Janus.Design;
using Janus.State;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Input;
using Windows.System;
using static Janus.State.AppStore;

namespace Janus.Employees;

/// <summary>Settings › 数字员工和团队: who there is to do the work, and the teams kept to be used again. Two halves of one page, switched at its top.</summary>
public sealed partial class PeoplePage : View
{
    private readonly AppStore root;
    private readonly EmployeesStore store;
    private readonly KeyedPanel trail = new() { Orientation = Orientation.Horizontal, Spacing = 8 }, body = new();
    private readonly Border unsaved = new() { HorizontalAlignment = HorizontalAlignment.Center, VerticalAlignment = VerticalAlignment.Bottom, Margin = new(0, 0, 0, 16) };
    private EmployeeEdit? edit;

    public PeoplePage(AppStore root, EmployeesStore store)
    {
        (this.root, this.store) = (root, store);
        Content = new Grid { Children = { Parts.Page(L.Text("数字员工和团队"), body, trail, width: 1000), unsaved } };
        Watch(root, Draw, nameof(AppStore.Setup), nameof(AppStore.SettingsPeople), nameof(AppStore.SettingsEmployee));
        _ = store.Opened();
    }

    private void Draw()
    {
        var pane = root.SettingsPeople;
        var recruiter = root.Employee(Recruiter) is { Archived: false };
        trail.Show(pane == PeoplePane.Employees ? [
            .. recruiter ? [new Keyed("recruiter", root.OffersRecruiter, Recruit)] : Array.Empty<Keyed>(),
            new("new", null, () => New(L.Text("新建数字员工"), () => root.NewEmployee())),
        ] : [new("new preset", null, () => New(L.Text("新建预设"), () => root.Show(new PresetSheet("", "", Wire.Crew.Empty))))]);

        var counts = (root.Employees.Count(e => !e.Archived), root.Presets.Count);
        body.Show([
            new("panes", (counts, pane), () => new Segmented<PeoplePane>(L.Text("数字员工和团队"),
                [(PeoplePane.Employees, L.Text($"数字员工 {counts.Item1}")), (PeoplePane.Presets, L.Text($"团队预设 {counts.Count}"))], pane, p => root.SettingsPeople = p) { Margin = new(0, 0, 0, 22) }),
            pane == PeoplePane.Presets ? new("presets", null, () => new PresetList(root))
                : root.Employees.Count == 0 ? new("nobody", null, () => Parts.Empty(L.Text("还没有数字员工。先建一位能当负责人的，再加几位帮手。")))
                : new("employees", null, () => new EmployeesPane(root, store)),
        ]);

        var now = pane == PeoplePane.Employees && store.Shown is { } shown ? store.Edit(shown) : null;
        if (now == edit) return;
        edit = now;
        unsaved.Child = now is null ? null : new UnsavedBar(store, now);
    }

    private static Button New(string words, Action click)
    {
        var button = Parts.Primary(words, click);
        button.Content = Parts.Line(6, Parts.Symbol(Icon.Plus, 12, Theme.OnAccent), Parts.Text(words, color: Theme.OnAccent));
        return button;
    }

    private Button Recruit()
    {
        var button = Parts.Plain(L.Text("找招聘顾问"), () => { });
        var menu = new MenuFlyout();
        if (root.OffersRecruiter) menu.Items.Add(Menus.Item(L.Text("聊聊要做的事，设计一组人"), () => _ = root.ChatWithRecruiter()));
        menu.Items.Add(Menus.Item(L.Text("看看名单，该合并谁、归档谁"), () => _ = store.AskTidy()));
        button.Flyout = menu;
        return button;
    }
}

/// <summary>What was changed of the one shown and is not saved: keeps it or lets it go. Saved by hand, not as it is written: each save is a version in its history.</summary>
internal sealed partial class UnsavedBar : View
{
    private readonly EmployeeEdit edit;
    private readonly TextBlock said = Parts.Text("", color: Theme.Dim);
    private readonly Button save, drop;

    public UnsavedBar(EmployeesStore store, EmployeeEdit edit)
    {
        this.edit = edit;
        save = Parts.Primary(L.Text("保存"), () => _ = store.Save(edit));
        save.KeyboardAccelerators.Add(new() { Key = VirtualKey.S, Modifiers = VirtualKeyModifiers.Control });
        drop = Parts.Plain(L.Text("放弃"), () => edit.Settle());
        said.Margin = new(0, 0, 12, 0);
        Content = new Border
        {
            Child = Parts.Line(8, said, drop, save), Padding = new(16, 8, 8, 8), Background = Theme.Up, BorderBrush = Theme.Line2, BorderThickness = new(1), CornerRadius = Radius.Box,
            Shadow = new Microsoft.UI.Xaml.Media.ThemeShadow(), Translation = new(0, 0, 24),
        };
        Watch(edit, Draw);
    }

    private void Draw()
    {
        Visibility = edit.Dirty ? Visibility.Visible : Visibility.Collapsed;
        said.Text = edit.Unnamed ? L.Text("名字还空着") : L.Text("改了还没保存");
        save.Content = edit.Saving ? L.Text("正在保存…") : L.Text("保存");
        (save.IsEnabled, drop.IsEnabled) = (!edit.Saving && !edit.Unnamed, !edit.Saving);
    }
}

/// <summary>The digital employees: 招聘顾问's suggestions, everyone listed, and the one chosen beside them.</summary>
internal sealed partial class EmployeesPane : View
{
    private readonly AppStore root;
    private readonly EmployeesStore store;
    private readonly Border tidy = new(), detail = new();
    private string? shown;

    public EmployeesPane(AppStore root, EmployeesStore store)
    {
        (this.root, this.store) = (root, store);
        Content = Parts.Column(0, tidy, new MasterDetail(new EmployeeList(root, store), detail));
        Watch(root, Draw, nameof(AppStore.Setup), nameof(AppStore.SettingsEmployee));
        Watch(store, () => tidy.Child = store.Tidy.Value is { } t && t["suggestions"].Array.Count > 0 ? new TidyBox(root, store, t) : null, nameof(EmployeesStore.Tidy));
    }

    private void Draw()
    {
        if (store.Shown?.Id == shown) return;
        shown = store.Shown?.Id;
        detail.Child = shown is null ? null : new EmployeeDetail(root, store, shown);
    }
}
