using Janus.Base;
using Janus.Design;
using Janus.State;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Windows.System;

namespace Janus.Settings;

/// <summary>The settings, filling the window: their pages down the side in place of the sidebar, grouped by what they serve (the app; who does the work; what everyone
/// shares), and the page chosen. 返回 or Esc shows the page they were opened from, unchanged. A setting that belongs to one feature stays on that feature's page.</summary>
public sealed partial class SettingsView : View
{
    private readonly AppStores stores;
    private readonly Func<SettingsTab, UIElement?> page;
    private readonly KeyedPanel side = new() { Padding = new(8, 4, 8, 8) };
    private readonly Border pane = Parts.Pane();
    private SettingsTab? on;

    /// <param name="page">A page of them: the shell knows them all.</param>
    public SettingsView(AppStores stores, Func<SettingsTab, UIElement?> page, double sideWidth)
    {
        (this.stores, this.page) = (stores, page);
        var grid = new Grid();
        grid.ColumnDefinitions.Add(new() { Width = new(sideWidth) });
        grid.ColumnDefinitions.Add(new());
        Grid.SetColumn(pane, 1);
        grid.Children.Add(new ScrollViewer { Content = side, HorizontalScrollBarVisibility = ScrollBarVisibility.Disabled });
        grid.Children.Add(pane);
        Content = grid;
        KeyDown += (_, e) =>
        {
            if (e.Key != VirtualKey.Escape) return;
            e.Handled = true;
            stores.Root.GoBack();
        };
        // What had the keyboard is under the settings now.
        Loaded += (_, _) => side.Descendant<Button>(b => ReferenceEquals(b.Tag, this))?.Focus(FocusState.Programmatic);
        Watch(stores.Root, Draw, nameof(AppStore.SettingsTab), nameof(AppStore.Setup));
    }

    private void Draw()
    {
        side.Show([
            Head(L.Text("应用")),
            Entry(SettingsTab.General, L.Text("通用"), Icon.Settings),
            Entry(SettingsTab.Permissions, L.Text("权限"), Icon.Lock),
            Entry(SettingsTab.About, L.Text("关于"), Icon.Info),
            Head(L.Text("谁来做")),
            Entry(SettingsTab.Agents, L.Text("Agent"), Icon.Terminal, stores.Root.AgentsWaiting),
            Entry(SettingsTab.Employees, L.Text("数字员工和团队"), Icon.People),
            Entry(SettingsTab.Steward, L.Text("管家"), Icon.Steward),
            Head(L.Text("共用")),
            Entry(SettingsTab.Library, L.Text("资源库"), Icon.Library),
            Entry(SettingsTab.Usage, L.Text("用量"), Icon.Chart),
        ]);
        if (on == stores.Root.SettingsTab) return;
        on = stores.Root.SettingsTab;
        pane.Child = page(stores.Root.SettingsTab);
    }

    private static Keyed Head(string title) => new(title, null, () =>
    {
        var head = Parts.Heading(Parts.Text(title, Face.Note, Theme.Faint));
        head.Margin = new(8, 14, 8, 6);
        return head;
    });

    private Keyed Entry(SettingsTab tab, string title, Icon icon, int waiting = 0)
    {
        var lit = stores.Root.SettingsTab == tab;
        return new($"{tab}", (lit, waiting), () =>
        {
            var line = Parts.Row(9, 1, new Grid { Width = 16, Children = { Parts.Symbol(icon, 14, lit ? Theme.Accent : Theme.Dim) } },
                Parts.Text(title, color: lit ? Theme.Ink : Theme.Dim), Parts.Waiting(waiting));
            var button = Parts.Entry(line, title, lit, () =>
            {
                stores.Root.OpenSettings(tab);
                // The one clicked is made anew, lit: the keyboard stays on it.
                DispatcherQueue.TryEnqueue(() => side.Descendant<Button>(b => ReferenceEquals(b.Tag, this))?.Focus(FocusState.Programmatic));
            });
            if (lit) button.Tag = this;
            return button;
        });
    }
}
