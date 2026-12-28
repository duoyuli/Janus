using Janus.Design;
using Janus.State;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;

namespace Janus.Shell;

/// <summary>The sidebar, and beside it the page it opened, in a pane of its own. What went wrong and what was done show over the page's top right corner.</summary>
internal sealed partial class MainPage : View
{
    /// <summary>How wide the sidebar is.</summary>
    private const double SidebarWidth = 268;

    private readonly AppStores stores;
    private readonly Grid grid = new();
    private readonly Border page = new() { Background = Theme.Pane, CornerRadius = Radius.Pane, Margin = new(0, 0, 8, 8), BorderBrush = Theme.Line, BorderThickness = new(1) };
    private readonly Sidebar sidebar;
    private object? on;

    public MainPage(AppStores stores)
    {
        this.stores = stores;
        sidebar = new(stores);
        grid.ColumnDefinitions.Add(new());
        grid.ColumnDefinitions.Add(new() { Width = new(1, GridUnitType.Star) });
        var notices = new Notices(stores.Root) { HorizontalAlignment = HorizontalAlignment.Right, VerticalAlignment = VerticalAlignment.Top, Margin = new(20) };
        foreach (var part in new FrameworkElement[] { page, notices })
        {
            Grid.SetColumn(part, 1);
            grid.Children.Add(part);
        }
        grid.Children.Insert(0, sidebar);
        Content = grid;
        Watch(stores.Sidebar, Fold, nameof(SidebarModel.Open));
        Watch(stores.Root, Turn, nameof(AppStore.Screen), nameof(AppStore.ShowingSettings));
    }

    private void Fold()
    {
        var open = stores.Sidebar.Open;
        grid.ColumnDefinitions[0].Width = new(open ? SidebarWidth : 8);
        sidebar.Visibility = open ? Visibility.Visible : Visibility.Collapsed;
    }

    /// <summary>The page the window is on, made when it is opened.</summary>
    private void Turn()
    {
        object? to = stores.Root.ShowingSettings ? typeof(AppStore) : stores.Root.Screen;
        if (Equals(on, to)) return;
        on = to;
        page.Child = Pages.Of(stores);
    }
}
