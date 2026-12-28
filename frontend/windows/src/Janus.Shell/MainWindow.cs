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
/// sidebar and the page it opened. Closing it quits: the service this app started stops with it.</summary>
public sealed class MainWindow : Window
{
    private readonly AppModel model;
    private readonly Grid root = new();
    private readonly Border content = new();
    private readonly TitleBar bar = new() { Title = "Janus" };
    private readonly Button menu;
    private AppStores? shown;
    private bool leaving, front;

    public MainWindow(AppModel model)
    {
        this.model = model;
        Title = "Janus";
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
        Appearance.Apply(root, model.Services.Defaults);
        Theme.Follow(root);
        AppWindow.Resize(new SizeInt32((int)(1180 * Scale), (int)(800 * Scale)));
        if (AppWindow.Presenter is OverlappedPresenter presenter) (presenter.PreferredMinimumWidth, presenter.PreferredMinimumHeight) = ((int)(720 * Scale), (int)(480 * Scale));
        bar.BackRequested += (_, _) => model.Stores?.Root.GoBack();
        bar.PaneToggleRequested += (_, _) => { if (model.Stores is { Root.Sheet: null, Sidebar: var side }) side.Open = !side.Open; };
        AddKeys();
        model.Changed += _ => Show();
        Activated += (_, e) =>
        {
            front = e.WindowActivationState != WindowActivationState.Deactivated;
            if (shown is not null) shown.Root.InFront = front;
        };
        AppWindow.Closing += OnClosing;
        model.Services.Notifier.Opened += alert =>
        {
            Come();
            model.Stores?.Root.Open(new Screen.Record(alert.Record, alert.Owner));
        };
        Show();
    }

    /// <summary>The window's page, whose theme and layer of dialogs are the window's.</summary>
    public FrameworkElement Page => root;

    /// <summary>The windows opened from its pages; null before there is one.</summary>
    public SideWindows? Windows => (content.Child as MainPage)?.Windows;

    /// <summary>What takes the person's clicks: the editor over the page while there is one, else the page.</summary>
    public UIElement Front => (content.Child as MainPage)?.Front is { } front and not MainPage ? front : root;

    /// <summary>Physical pixels to one of the page's, before there is a page to ask.</summary>
    private double Scale => root.XamlRoot?.RasterizationScale ?? NativeWindow.Scale(this);

    /// <summary>The pages while there are stores, else what is known of the service. Not made again while the stores stay.</summary>
    private void Show()
    {
        if (content.Child is not null && ReferenceEquals(shown, model.Stores)) return;
        if (shown is not null) shown.Root.Changed -= OnRoot;
        shown = model.Stores;
        content.Child = shown is null ? new StartupPage(model) : new MainPage(shown);
        if (shown is not null)
        {
            shown.Root.Changed += OnRoot;
            shown.Root.InFront = front;
        }
        OnRoot("");
    }

    /// <summary>In another language everything is said anew.</summary>
    public void Redraw()
    {
        content.Child = null;
        Parts.Named(menu, L.Text("窗口菜单"));
        Show();
    }

    private void OnRoot(string property)
    {
        if (property == nameof(AppStore.LanguageChanged))
        {
            Redraw();
            return;
        }
        bar.IsBackButtonEnabled = shown?.Root.CanGoBack == true;
        bar.IsBackButtonVisible = shown is not null;
        bar.IsPaneToggleButtonVisible = shown is { Root.ShowingSettings: false };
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
    }

    // MARK: Leaving

    /// <summary>Asked first when something is at work; then the service stops, and the app ends.</summary>
    private async void OnClosing(AppWindow sender, AppWindowClosingEventArgs e)
    {
        e.Cancel = true;
        await Quit();
    }

    public async Task Quit()
    {
        if (leaving) return;
        leaving = true;
        if (!await model.MayQuit())
        {
            leaving = false;
            return;
        }
        AppWindow.Hide();
        model.Close();
        Application.Current.Exit();
    }
}
