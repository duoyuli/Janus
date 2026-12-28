using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Controls.Primitives;
using Microsoft.UI.Xaml.Input;

namespace Janus.Design;

/// <summary>Something of the app's own that opens under a button: a list to pick from, a field with what goes with it. For plain commands a menu does.</summary>
public static class Popover
{
    /// <summary>Open <paramref name="content"/>, made anew each time, under <paramref name="button"/> when it is clicked. It is given what closes it.</summary>
    /// <param name="width">How wide it is.</param>
    /// <param name="most">The widest its longest line may make it; <paramref name="width"/> when not said.</param>
    public static T Under<T>(T button, double width, Func<Action, UIElement> content, double? most = null) where T : Button
    {
        button.Click += (_, _) => Open(button, width, content, most);
        return button;
    }

    /// <param name="over">It opens above rather than below.</param>
    /// <param name="closed">Told once it is closed, however that was.</param>
    public static void Open(FrameworkElement under, double width, Func<Action, UIElement> content, double? most = null, bool over = false, Action? closed = null)
    {
        var look = new Style(typeof(FlyoutPresenter));
        foreach (var (property, value) in new (DependencyProperty, object)[]
        {
            (Control.PaddingProperty, new Thickness(6)), (FrameworkElement.MinWidthProperty, width), (FrameworkElement.MaxWidthProperty, most ?? width), (FrameworkElement.MaxHeightProperty, 520.0),
            (Control.BackgroundProperty, Theme.Pane), (Control.BorderBrushProperty, Theme.Line2), (Control.CornerRadiusProperty, Radius.Pane), (ScrollViewer.HorizontalScrollModeProperty, ScrollMode.Disabled),
            (ScrollViewer.HorizontalScrollBarVisibilityProperty, ScrollBarVisibility.Disabled),
        }) look.Setters.Add(new Setter(property, value));
        var flyout = new Flyout { FlyoutPresenterStyle = look, Placement = over ? FlyoutPlacementMode.TopEdgeAlignedLeft : FlyoutPlacementMode.BottomEdgeAlignedLeft };
        if (closed is not null) flyout.Closed += (_, _) => closed();
        flyout.Content = content(flyout.Hide);
        // The arrows go from row to row, as in a menu.
        flyout.Content.XYFocusKeyboardNavigation = XYFocusKeyboardNavigationMode.Enabled;
        flyout.ShowAt(under);
    }
}
