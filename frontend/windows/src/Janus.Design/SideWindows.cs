using Microsoft.UI.Windowing;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Input;
using Windows.Graphics;
using Windows.System;

namespace Janus.Design;

/// <summary>The app's windows besides the main one, one for each thing shown, brought forward when it is opened again.</summary>
public sealed class SideWindows
{
    private readonly Dictionary<string, Window> open = [];

    /// <summary>What each shows.</summary>
    public IEnumerable<string> Shown => open.Keys;

    /// <summary>The page of the window that shows <paramref name="key"/>; null while there is none.</summary>
    public FrameworkElement? Page(string key) => open.GetValueOrDefault(key)?.Content as FrameworkElement;

    /// <summary>Show <paramref name="key"/> in a window of its own, in the look of the one <paramref name="from"/> is in.</summary>
    public void Show(string key, string title, FrameworkElement from, SizeInt32 size, SizeInt32 least, Func<UIElement> make)
    {
        if (open.TryGetValue(key, out var there))
        {
            there.Activate();
            return;
        }
        var owner = (FrameworkElement)from.XamlRoot.Content;
        var scale = from.XamlRoot.RasterizationScale;
        var page = new Grid { Background = Theme.Pane, RequestedTheme = owner.ActualTheme };
        page.Children.Add(make());
        var window = new Window { Title = title, Content = page };
        void Follow(FrameworkElement sender, object _) => page.RequestedTheme = owner.ActualTheme;
        owner.ActualThemeChanged += Follow;
        window.Closed += (_, _) =>
        {
            owner.ActualThemeChanged -= Follow;
            open.Remove(key);
        };
        var close = new KeyboardAccelerator { Key = VirtualKey.W, Modifiers = VirtualKeyModifiers.Control };
        close.Invoked += (_, e) =>
        {
            e.Handled = true;
            window.Close();
        };
        page.KeyboardAccelerators.Add(close);
        page.KeyboardAcceleratorPlacementMode = KeyboardAcceleratorPlacementMode.Hidden;
        window.AppWindow.Resize(new((int)(size.Width * scale), (int)(size.Height * scale)));
        if (window.AppWindow.Presenter is OverlappedPresenter presenter)
            (presenter.PreferredMinimumWidth, presenter.PreferredMinimumHeight) = ((int)(least.Width * scale), (int)(least.Height * scale));
        open[key] = window;
        window.Activate();
    }
}
