using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Controls.Primitives;

namespace Janus.Design;

/// <summary>What can be done to something, in a menu made as it opens: under a button, and under the pointer (or from the keyboard) on the thing itself.</summary>
public static class Menus
{
    /// <summary>One command; <paramref name="destroys"/> marks one that takes something away.</summary>
    public static MenuFlyoutItem Item(string words, Action click, bool destroys = false, bool enabled = true)
    {
        var item = new MenuFlyoutItem { Text = words, IsEnabled = enabled };
        if (destroys) item.Foreground = Theme.Del;
        item.Click += (_, _) => click();
        return item;
    }

    /// <summary>Give <paramref name="element"/> a menu of its own.</summary>
    public static T On<T>(T element, Func<IEnumerable<MenuFlyoutItemBase>> items) where T : UIElement
    {
        element.ContextFlyout = Of(items);
        return element;
    }

    /// <summary>「…」, which opens the menu.</summary>
    public static Button More(string label, Func<IEnumerable<MenuFlyoutItemBase>> items)
    {
        var button = Parts.Symbol(Icon.More, label, () => { });
        var menu = Of(items);
        menu.Placement = FlyoutPlacementMode.BottomEdgeAlignedRight;
        button.Flyout = menu;
        return button;
    }

    /// <summary><paramref name="row"/> with 「…」 at its end, which keeps to its own clicks, and the same menu on the whole of it.</summary>
    public static Grid Row(FrameworkElement row, string label, Func<IEnumerable<MenuFlyoutItemBase>> items) => On(Parts.Row(0, 0, row, More(label, items)), items);

    /// <summary>Its placement is left alone: with `Auto`, one that opens under the pointer throws instead (WinUI 2.7).</summary>
    private static MenuFlyout Of(Func<IEnumerable<MenuFlyoutItemBase>> items)
    {
        var menu = new MenuFlyout();
        menu.Opening += (_, _) =>
        {
            menu.Items.Clear();
            foreach (var item in items()) menu.Items.Add(item);
        };
        return menu;
    }
}
