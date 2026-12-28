using Janus.Base;
using Janus.Design;
using Janus.Platform;
using Janus.State;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Windows.System;

namespace Janus.Settings;

/// <summary>Settings › 通用: the app's preferences: language, time zone, appearance, the send key, opening with Windows, and whether other devices may open the Artifact pages.</summary>
public sealed partial class GeneralPage : View
{
    private readonly AppStore root;
    private readonly PreferencesStore store;
    private readonly KeyedPanel rows = new();

    public GeneralPage(AppStores stores)
    {
        (root, store) = (stores.Root, stores.Preferences);
        Content = Parts.Page(L.Text("通用"), rows);
        Watch(store, Draw);
        Loaded += (_, _) =>
        {
            ReadAgain();
            _ = store.LoadTimeZone();
            XamlRoot.Changed += OnRoot;
            front = XamlRoot.IsHostVisible;
        };
        Unloaded += (_, _) => { if (XamlRoot is { } was) was.Changed -= OnRoot; };
    }

    private bool front;

    /// <summary>What Windows and the network decide, read again whenever the window comes back on screen.</summary>
    private void OnRoot(XamlRoot sender, XamlRootChangedEventArgs args)
    {
        if (sender.IsHostVisible && !front) ReadAgain();
        front = sender.IsHostVisible;
    }

    private void ReadAgain()
    {
        store.LoadAtLogin();
        _ = store.LoadOtherDevices();
    }

    private void Draw()
    {
        var look = Appearance.Saved(root.Services.Defaults);
        var (login, others) = (store.AtLogin, store.OtherDevices);
        List<Keyed> all =
        [
            new("language", null, Speaks),
            new("zone", store.TimeZoneShown, () => Parts.Setting(L.Text("时区"), L.Text("值班、简报和界面上的时间都按它"), Zone())),
            new("look", null, () => Parts.Setting(L.Text("外观"), "", new Segmented<string>(L.Text("外观"), Appearance.Choices.Select(c => (c.Kept, c.Title)), look,
                kept => Appearance.Choose(kept, (FrameworkElement)XamlRoot.Content, root.Services.Defaults)))),
            new("send", store.SendKey, () => Parts.Setting(L.Text("发送消息"), store.SendKey == SendKey.Enter ? L.Text("现在 Shift+Enter 换行，Ctrl+Enter 也能发送。") : L.Text("现在 Enter 换行。"),
                new Segmented<SendKey>(L.Text("发送消息"), [(SendKey.Enter, L.Text("Enter 发送")), (SendKey.ControlEnter, L.Text("Ctrl+Enter 发送"))], store.SendKey, key => store.SendKey = key))),
        ];
        // An app run from source has nothing for Windows to open.
        if (login is { } now) all.Add(new("login", now, () => AtLogin(now)));
        // Nor is there a switch where other devices are not let in.
        if (others is not null) all.Add(new("others", others, () => Parts.Setting(L.Text("在别的设备上看 Artifact"), others["detail"].Str,
            new Switch(L.Text("在别的设备上看 Artifact"), others["enabled"].Truthy, store.SetOtherDevices))));
        rows.Show(all);
    }

    private Border Speaks() => Parts.Setting(L.Text("语言"), L.Text("Janus 的界面用的语言"), new ChoiceField(L.Text("语言"),
        [new($"{AppLanguage.System}", L.Text("跟随系统")), new($"{AppLanguage.Chinese}", "简体中文"), new($"{AppLanguage.English}", "English")], $"{LanguageSettings.Shared.Selection}", picked =>
        {
            LanguageSettings.Shared.Selection = Enum.Parse<AppLanguage>(picked);
            _ = root.LanguageChanged();
        }));

    private Border AtLogin(Startup now)
    {
        var turn = new Switch(L.Text("开机时打开"), now != Startup.Off, on => Task.FromResult(store.OpenAtLogin(on)));
        return Parts.Setting(L.Text("开机时打开"), now == Startup.Blocked ? L.Text("还要在 Windows 设置 › 应用 › 启动里打开 Janus") : L.Text("登录 Windows 时自动打开，值班和管家照常按时开工"),
            Parts.Line(12, now == Startup.Blocked ? Parts.Plain(L.Text("打开 Windows 设置"), () => root.Services.Startup?.OpenSettings()) : null, turn));
    }

    // MARK: The time zone

    private Button Zone()
    {
        var button = Parts.Plain(L.Text("时区"), () => { });
        button.Content = Parts.Row(8, 0, Parts.Text(store.TimeZoneShown), Parts.Symbol(Icon.ChevronDown, 10, Theme.Faint));
        (button.IsEnabled, button.MinHeight) = (store.TimeZone is not null, 34);
        Microsoft.UI.Xaml.Automation.AutomationProperties.SetItemStatus(button, store.TimeZoneShown);
        return Popover.Under(button, 360, Search);
    }

    /// <summary>The zones, found by typing a part of the name (`shang`, `New_York`) or of the offset (`+08`); 「跟随系统」 is first while nothing is typed.</summary>
    private StackPanel Search(Action close)
    {
        var zone = store.TimeZone ?? Json.Null;
        var typed = "";
        var found = new ListView { SelectionMode = ListViewSelectionMode.None, IsItemClickEnabled = true, Height = 300 };
        Many<Json> shown = [];
        void Pick(string id)
        {
            close();
            _ = store.SetTimeZone(id);
        }
        void Find()
        {
            shown = [.. PreferencesStore.Matching(zone["zones"].Array, typed)];
            found.Items.Clear();
            IEnumerable<(string Id, string Label)> rows = shown.Select(z => (z["id"].Str, z["label"].Str));
            if (typed.Length == 0) rows = rows.Prepend(("", zone["system"].Str));
            foreach (var (id, label) in rows)
            {
                var row = Parts.Row(8, 0, Parts.Text(label), id == zone["zone"].Str ? Parts.Symbol(Icon.Check, 12, Theme.Ink) : null);
                found.Items.Add(Parts.Named(new ListViewItem { Content = row, Tag = id, MinHeight = 32, HorizontalContentAlignment = HorizontalAlignment.Stretch }, label));
            }
            if (found.Items.Count == 0) found.Items.Add(new ListViewItem { Content = Parts.Text(L.Text("没有找到这个时区"), color: Theme.Faint), IsEnabled = false });
        }
        found.ItemClick += (_, e) => { if (found.Items.OfType<ListViewItem>().FirstOrDefault(i => ReferenceEquals(i.Content, e.ClickedItem) || ReferenceEquals(i, e.ClickedItem))?.Tag is string id) Pick(id); };
        var field = new TextField(L.Text("搜索时区，比如 Shanghai、+08"), "", now =>
        {
            typed = now.Trim();
            Find();
        }, L.Text("搜索时区，比如 Shanghai、+08"));
        field.KeyDown += (_, e) =>
        {
            if (e.Key != VirtualKey.Enter || typed.Length == 0 || shown.Count == 0) return;
            e.Handled = true;
            Pick(shown[0]["id"].Str);
        };
        field.Loaded += (_, _) => field.TakeFocus();
        Find();
        return Parts.Column(8, field, found);
    }
}
