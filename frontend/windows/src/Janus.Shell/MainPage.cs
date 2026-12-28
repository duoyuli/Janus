using Janus.Design;
using Janus.Review;
using Janus.Settings;
using Janus.State;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Input;

namespace Janus.Shell;

/// <summary>The sidebar, and beside it the page it opened, in a pane of its own; the settings, while they are open, over both; an editor over everything. What went wrong
/// and what was done show over the top right corner, or in the editor.</summary>
internal sealed partial class MainPage : View
{
    /// <summary>How wide the sidebar is.</summary>
    private const double SidebarWidth = 268;

    private readonly AppStores stores;
    private readonly Grid grid = new();
    private readonly Border page = Parts.Pane(), settings = new();
    private readonly Grid under = new(), cover = new() { Background = Theme.Veil, Visibility = Visibility.Collapsed };
    private readonly Sidebar sidebar;
    private Screen? on;
    private string? open;
    /// <summary>The first steps were asked for this often when the sidebar last opened on them.</summary>
    private int asked;
    /// <summary>What had the keyboard when the editor opened, and has it again after.</summary>
    private Control? before;

    public MainPage(AppStores stores)
    {
        this.stores = stores;
        asked = stores.Root.GetStartedAsked;
        sidebar = new(stores);
        Windows = new(stores.Root.Services.Defaults);
        grid.ColumnDefinitions.Add(new());
        grid.ColumnDefinitions.Add(new() { Width = new(1, GridUnitType.Star) });
        Grid.SetColumn(page, 1);
        grid.Children.Add(sidebar);
        grid.Children.Add(page);
        under.Children.Add(grid);
        under.Children.Add(settings);
        // Under the bar of the page, whose buttons stay in reach.
        under.Children.Add(new Notices(stores.Root) { HorizontalAlignment = HorizontalAlignment.Right, VerticalAlignment = VerticalAlignment.Top, Margin = new(20, 54, 20, 20) });
        Content = new Grid { Children = { under, cover } };
        void Read(IReadOnlyList<string> picked)
        {
            foreach (var path in picked) new Documents(stores.Root, Windows).Open(DocSource.Local, path, this);
        }
        Loaded += (_, _) => stores.Root.DocumentsPicked += Read;
        Unloaded += (_, _) => stores.Root.DocumentsPicked -= Read;
        Watch(stores.Sidebar, Fold, nameof(SidebarModel.Open));
        Watch(stores.Root, Turn, nameof(AppStore.Screen), nameof(AppStore.ShowingSettings));
        Watch(stores.Root, Cover, nameof(AppStore.Sheet));
        Watch(stores.Root, () =>
        {
            if (asked == stores.Root.GetStartedAsked) return;
            asked = stores.Root.GetStartedAsked;
            stores.Sidebar.Open = true;
        }, nameof(AppStore.GetStartedAsked));
    }

    /// <summary>The windows opened from its pages: they stay while it goes from one page to another.</summary>
    public SideWindows Windows { get; }

    /// <summary>What takes the person's clicks: the editor while there is one.</summary>
    public UIElement Front => open is null ? this : cover;

    private void Fold()
    {
        var shown = stores.Sidebar.Open;
        grid.ColumnDefinitions[0].Width = new(shown ? SidebarWidth : 8);
        sidebar.Visibility = shown ? Visibility.Visible : Visibility.Collapsed;
    }

    /// <summary>The page the window is on, made when it is opened; it stays as it is under the settings.</summary>
    private void Turn()
    {
        var inSettings = stores.Root.ShowingSettings;
        if (inSettings != settings.Child is not null) settings.Child = inSettings ? new SettingsView(stores, tab => Pages.Settings(stores, tab), SidebarWidth) : null;
        grid.Visibility = inSettings ? Visibility.Collapsed : Visibility.Visible;
        if (Equals(on, stores.Root.Screen)) return;
        on = stores.Root.Screen;
        page.Child = Pages.Of(stores, Windows);
    }

    private void Cover()
    {
        var sheet = stores.Root.Sheet;
        if (sheet?.Id == open) return;
        // Made anew under an open editor, as in another language, it is in no window yet and nothing had the keyboard.
        if (open is null) before = XamlRoot is { } at ? FocusManager.GetFocusedElement(at) as Control : null;
        open = sheet?.Id;
        cover.Children.Clear();
        cover.Visibility = sheet is null ? Visibility.Collapsed : Visibility.Visible;
        if (sheet is null)
        {
            // Gone with what the editor changed, the keyboard goes to the page.
            if (before is not { IsLoaded: true } || !before.Focus(FocusState.Programmatic)) (FocusManager.FindFirstFocusableElement(under) as Control)?.Focus(FocusState.Programmatic);
            before = null;
            return;
        }
        var frame = Pages.Sheet(stores, sheet);
        frame.Told = new Notices(stores.Root, sheet.Id);
        cover.Children.Add(frame);
    }
}
