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
        void Add(string label, string keys, Action<AppStores> run) => menu.Items.Add(Item(label, keys, stores is not null, () => run(stores!)));
        Add(L.Text("新建"), "Ctrl+N", s => s.Root.Open(new Screen.Start(StartPlace.Anywhere)));
        Add(L.Text("新建临时对话"), "Ctrl+Alt+N", s => s.Root.Open(new Screen.Start(StartPlace.InNone)));
        menu.Items.Add(new MenuFlyoutSeparator());
        Add(stores?.Sidebar.Open == false ? L.Text("显示侧栏") : L.Text("隐藏侧栏"), "Ctrl+B", s => s.Sidebar.Open = !s.Sidebar.Open);
        menu.Items.Add(Item(L.Text("前进"), "Alt+→", stores?.Root.CanGoForward == true, () => stores!.Root.GoForward()));
        Add(L.Text("刷新"), "F5", s => _ = s.Root.ReadAll());
        menu.Items.Add(new MenuFlyoutSeparator());
        menu.Items.Add(Looks(window, model.Services.Defaults));
        menu.Items.Add(Languages(window, model));
        menu.Items.Add(Item(L.Text("打开日志"), "", true, () => model.Services.Effects.Reveal(model.Backend.Home.Logs)));
        Add(L.Text("设置…"), "Ctrl+,", s => s.Root.OpenSettings());
        menu.Items.Add(new MenuFlyoutSeparator());
        menu.Items.Add(Item(L.Text("退出 Janus"), "", true, () => _ = window.Quit()));
        return menu;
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
