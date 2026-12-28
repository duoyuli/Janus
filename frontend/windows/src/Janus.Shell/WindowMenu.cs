using Janus.Base;
using Janus.Design;
using Janus.State;
using Microsoft.UI.Xaml.Controls;

namespace Janus.Shell;

/// <summary>The menu of the title bar: what the window can do, with the keys that do it. What does not apply now stays, disabled.</summary>
internal static class WindowMenu
{
    public static MenuFlyout Make(MainWindow window, AppModel model)
    {
        var stores = model.Stores;
        var menu = new MenuFlyout();
        void Add(IEnumerable<MenuFlyoutItemBase> items)
        {
            foreach (var item in items) menu.Items.Add(item);
        }
        Add(Of(WindowCommand.Places.New, stores));
        Add([new MenuFlyoutSeparator(), Part(L.Text("显示"), WindowCommand.Places.Show, stores), Part(L.Text("任务"), WindowCommand.Places.Task, stores)]);
        Add([new MenuFlyoutSeparator(), Looks(window, model.Services.Defaults), Languages(window, model)]);
        Add([new MenuFlyoutSeparator(), .. Of(WindowCommand.Places.Help, stores), Item(L.Text("打开日志"), "", true, () => model.Services.Effects.Reveal(model.Backend.Home.Logs))]);
        Add(Of(WindowCommand.Places.Settings, stores));
        Add([new MenuFlyoutSeparator(), Item(L.Text("退出 Janus"), "", true, () => _ = window.Quit())]);
        return menu;
    }

    private static IEnumerable<MenuFlyoutItemBase> Of(WindowCommand.Places place, AppStores? stores) =>
        from command in WindowCommand.All
        where command.Place == place
        let label = command.Label(stores)
        where label is not null
        select Item(label, command.Keys, stores is not null && command.On(stores), () => command.Run(stores!));

    private static MenuFlyoutSubItem Part(string label, WindowCommand.Places place, AppStores? stores)
    {
        var part = new MenuFlyoutSubItem { Text = label };
        foreach (var item in Of(place, stores)) part.Items.Add(item);
        return part;
    }

    private static MenuFlyoutItem Item(string label, string keys, bool on, Action run)
    {
        var item = new MenuFlyoutItem { Text = label, KeyboardAcceleratorTextOverride = keys, IsEnabled = on };
        item.Click += (_, _) => run();
        return item;
    }

    private static MenuFlyoutSubItem Looks(MainWindow window, Defaults defaults)
    {
        var looks = new MenuFlyoutSubItem { Text = L.Text("外观") };
        foreach (var (kept, title, _) in Appearance.Choices) looks.Items.Add(Choice("look", title, kept == Appearance.Saved(defaults), () => Appearance.Choose(kept, window.Page, defaults)));
        return looks;
    }

    private static MenuFlyoutSubItem Languages(MainWindow window, AppModel model)
    {
        var languages = new MenuFlyoutSubItem { Text = L.Text("语言") };
        foreach (var (language, title) in new[] { (AppLanguage.System, L.Text("跟随系统")), (AppLanguage.Chinese, "简体中文"), (AppLanguage.English, "English") })
            languages.Items.Add(Choice("language", title, LanguageSettings.Shared.Selection == language, () =>
            {
                LanguageSettings.Shared.Selection = language;
                if (model.Stores is { } stores) _ = stores.Root.LanguageChanged();
                else window.Redraw();
            }));
        return languages;
    }

    private static RadioMenuFlyoutItem Choice(string group, string title, bool on, Action choose)
    {
        var item = new RadioMenuFlyoutItem { Text = title, GroupName = group, IsChecked = on };
        item.Click += (_, _) => choose();
        return item;
    }
}
