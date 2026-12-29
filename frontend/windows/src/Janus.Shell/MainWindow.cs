using Janus.Base;
using Janus.Design;
using Janus.State;
using Microsoft.UI.Windowing;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Input;
using Windows.Foundation;
using Windows.Graphics;
using Windows.System;

namespace Janus.Shell;

/// <summary>The one window: Windows' title bar with 返回, the sidebar's switch and the menu, and under it the start-up page or, once the service answers, the
/// sidebar and the page it opened. Closed, it is put away and Janus goes on by the clock of the taskbar; quitting there or in its menu stops the service this app started.</summary>
public sealed class MainWindow : Window
{
    private readonly AppModel model;
    private readonly Grid root = new();
    private readonly Border content = new();
    private readonly TitleBar bar = new() { Title = "Janus", IsTabStop = false };
    private readonly Button menu;
    private readonly TrayIcon tray;
    private readonly WindowMemory memory;
    private AppStores? shown;
    private bool leaving, front;
    /// <summary>The page has times in the zone from before; it is made anew once no editor is open, which would lose what is written in it.</summary>
    private bool stale;

    /// <param name="putAway">It opens by the clock only.</param>
    public MainWindow(AppModel model, bool putAway = false)
    {
        this.model = model;
        Title = "Janus";
        WindowIcon.Give(this);
        root.Background = Theme.Ground;
        root.RowDefinitions.Add(new() { Height = GridLength.Auto });
        root.RowDefinitions.Add(new());
        Grid.SetRow(content, 1);
        menu = Parts.Symbol(Icon.More, L.Text("窗口菜单"), () => { });
        menu.Click += (_, _) => WindowMenu.Make(this, model).ShowAt(menu);
        bar.RightHeader = menu;
        root.Children.Add(bar);
        root.Children.Add(content);
        Content = root;
        ExtendsContentIntoTitleBar = true;
        SetTitleBar(bar);
        bar.Loaded += (_, _) => NameBar();
        Appearance.Apply(root, model.Services.Defaults);
        Appearance.Frame(this);
        Theme.Follow(root);
        memory = new WindowMemory(this, model.Services.Defaults, "janus.window", new SizeInt32((int)(1180 * Scale), (int)(800 * Scale)), new SizeInt32((int)(720 * Scale), (int)(480 * Scale)), putAway: putAway);
        bar.BackRequested += (_, _) => model.Stores?.Root.GoBack();
        bar.PaneToggleRequested += (_, _) => { if (model.Stores is { Root.Sheet: null, Sidebar: var side }) side.Open = !side.Open; };
        AddKeys();
        model.Changed += _ => Show();
        // Put away it can still be the one in front, while its menu by the clock is open.
        Activated += (_, e) => BeFront(e.WindowActivationState != WindowActivationState.Deactivated && AppWindow.IsVisible);
        AppWindow.Closing += OnClosing;
        model.Services.Notifier.Opened += alert =>
        {
            Come();
            model.Stores?.Root.Open(new Screen.Record(alert.At.Id, alert.At.Owner));
        };
        tray = new(this);
        tray.Chosen += Come;
        tray.MenuAsked += (x, y) =>
        {
            if (tray.Choose(Tray.Menu(model.Stores), x, y)?.Does is { } what) Do(what);
        };
        tray.SessionEnds += Leave;
        Show();
    }

    /// <summary>The window's page, whose theme and layer of dialogs are the window's.</summary>
    public FrameworkElement Page => root;

    /// <summary>The windows opened from its pages; null before there is one.</summary>
    public SideWindows? Windows => (content.Child as MainPage)?.Windows;

    /// <summary>Those of each page there was: they stay open as it is made again, in another language or with the service back.</summary>
    private readonly List<SideWindows> beside = [];

    /// <summary>What takes the person's clicks: the editor over the page while there is one, else the page.</summary>
    public UIElement Front => (content.Child as MainPage)?.Front is { } front and not MainPage ? front : root;

    /// <summary>Physical pixels to one of the page's, before there is a page to ask.</summary>
    private double Scale => root.XamlRoot?.RasterizationScale ?? Dpi.Of(AppWindow);

    /// <summary>The pages while there are stores, else what is known of the service. Not made again while the stores stay.</summary>
    private void Show()
    {
        if (content.Child is not null && ReferenceEquals(shown, model.Stores)) return;
        if (shown is not null)
        {
            shown.Root.Changed -= OnRoot;
            shown.Root.Inbox.Changed -= SayTray;
        }
        shown = model.Stores;
        content.Child = shown is null ? new StartupPage(model) : new MainPage(shown);
        if (Windows is { } windows) beside.Add(windows);
        if (shown is not null)
        {
            shown.Root.Changed += OnRoot;
            shown.Root.Inbox.Changed += SayTray;
            shown.Root.InFront = front;
        }
        OnRoot("");
        SayTray("");
    }

    /// <summary>In another language, or another time zone, everything is said anew.</summary>
    public void Redraw()
    {
        stale = false;
        content.Child = null;
        NameBar();
        Show();
    }

    /// <summary>The bar's buttons in the app's language: the ones it brings itself are called in that of Windows.</summary>
    private void NameBar()
    {
        Name(menu, L.Text("窗口菜单"));
        Name(bar.Descendant<Button>(b => b.Name == "PART_BackButton"), L.Text("返回"));
        Name(bar.Descendant<Button>(b => b.Name == "PART_PaneToggleButton"), L.Text("侧栏"));

        static void Name(Button? button, string label)
        {
            if (button is not null) ToolTipService.SetToolTip(Parts.Named(button, label), label);
        }
    }

    private void OnRoot(string property)
    {
        stale |= property == nameof(AppStore.TimesChanged);
        if (property == nameof(AppStore.LanguageChanged) || stale && shown?.Root.Sheet is null)
        {
            Redraw();
            return;
        }
        bar.IsBackButtonEnabled = shown?.Root.CanGoBack == true;
        var toggles = shown is { Root.ShowingSettings: false };
        // One shown for the first time is made then.
        var made = !bar.IsBackButtonVisible && shown is not null || !bar.IsPaneToggleButtonVisible && toggles;
        (bar.IsBackButtonVisible, bar.IsPaneToggleButtonVisible) = (shown is not null, toggles);
        if (made) NameBar();
        // Under an editor nothing else is done until it is closed.
        menu.IsEnabled = shown?.Root.Sheet is null;
    }

    private void AddKeys()
    {
        // Held down a key comes again and again: a command is done once.
        var held = false;
        root.PreviewKeyDown += (_, e) => held = e.KeyStatus.WasKeyDown;
        root.KeyboardAcceleratorPlacementMode = KeyboardAcceleratorPlacementMode.Hidden;
        foreach (var command in WindowCommand.All.Where(c => c.Keys.Length > 0 && !c.InField))
        {
            var (key, with) = Pressed(command.Keys);
            var accelerator = new KeyboardAccelerator { Key = key, Modifiers = with };
            accelerator.Invoked += (_, e) =>
            {
                if (model.Stores is not { Root.Sheet: null } stores || !command.On(stores)) return;
                e.Handled = true;
                if (!held) command.Run(stores);
            };
            root.KeyboardAccelerators.Add(accelerator);
        }
    }

    /// <summary>The key and those held with it, from how the menu writes them.</summary>
    private static (VirtualKey Key, VirtualKeyModifiers With) Pressed(string keys)
    {
        var parts = keys.Split('+');
        var with = parts[..^1].Aggregate(VirtualKeyModifiers.None, (all, part) => all | part switch
        {
            "Ctrl" => VirtualKeyModifiers.Control,
            "Shift" => VirtualKeyModifiers.Shift,
            "Alt" => VirtualKeyModifiers.Menu,
            _ => throw new ArgumentException($"no key {part}", nameof(keys)),
        });
        return (parts[^1] switch
        {
            // The comma key, which has no name of its own.
            "," => (VirtualKey)188,
            "←" => VirtualKey.Left,
            "→" => VirtualKey.Right,
            [>= '0' and <= '9' or >= 'A' and <= 'Z'] one => (VirtualKey)one[0],
            var name => Enum.Parse<VirtualKey>(name),
        }, with);
    }

    /// <summary>Before all others, wherever it was: behind them or taken down to the taskbar.</summary>
    public void Come()
    {
        AppWindow.Show();
        if (AppWindow.Presenter is OverlappedPresenter { State: OverlappedPresenterState.Minimized } presenter) presenter.Restore();
        Activate();
        NativeWindow.Front(this);
        BeFront(NativeWindow.IsFront(this));
    }

    private void BeFront(bool now)
    {
        var came = now && !front;
        front = now;
        if (shown is null) return;
        shown.Root.InFront = now;
        if (now) shown.Preferences.LookAtSystemZone();
        // Merged or committed in a terminal meanwhile: reading the lists has the service look.
        if (came) _ = shown.Root.LoadSidebar();
    }

    // MARK: By the clock

    /// <summary>Whether Janus shows by the clock, as far as is known.</summary>
    public bool InTray => tray.Shown;

    /// <summary>The same, once the taskbar was asked.</summary>
    public Task<bool> StaysInTray() => tray.Stays();

    private void SayTray(string _) => tray.Say(Tray.Hint(shown), Tray.Waits(shown));

    /// <summary>What a line of the menu by the clock does.</summary>
    public void Do(TrayDoes what)
    {
        if (what is not (TrayDoes.Logs or TrayDoes.Quit)) Come();
        var root = model.Stores?.Root;
        switch (what)
        {
            case TrayDoes.Inbox: root?.Open(new Screen.Inbox()); break;
            case TrayDoes.New: root?.Open(new Screen.Start(StartPlace.Anywhere)); break;
            case TrayDoes.NewLoose: root?.Open(new Screen.Start(StartPlace.InNone)); break;
            case TrayDoes.Settings: root?.OpenSettings(); break;
            case TrayDoes.Updates: _ = root?.CheckForUpdates(); break;
            case TrayDoes.Logs: model.Services.Effects.Reveal(model.Backend.Home.Logs); break;
            case TrayDoes.Quit: _ = Quit(); break;
        }
    }

    // MARK: Leaving

    /// <summary>The window is put away, as it stands; where nothing by the clock would bring it back, the app quits.</summary>
    private async void OnClosing(AppWindow sender, AppWindowClosingEventArgs e)
    {
        e.Cancel = true;
        if (!await tray.Stays()) await Quit();
        else if (await model.MayPutAway() && !leaving)
        {
            AppWindow.Hide();
            BeFront(false);
        }
    }

    /// <summary>Asked first when something is at work; then the service stops, and the app ends.</summary>
    public async Task Quit()
    {
        if (leaving) return;
        leaving = true;
        if (!await model.MayQuit(Come))
        {
            leaving = false;
            return;
        }
        End();
    }

    /// <summary>Without asking: Windows ends the session, or an update waits for the app to end.</summary>
    public void Leave()
    {
        leaving = true;
        End();
    }

    private void End()
    {
        memory.Settle();
        AppWindow.Hide();
        foreach (var windows in beside) windows.Close();
        model.Close();
        // Last, for the taskbar may keep it waiting, and at the session's end Windows gives the app a few seconds.
        tray.Dispose();
        Application.Current.Exit();
    }
}
