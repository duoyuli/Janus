using Janus.Shell;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Automation.Peers;
using Microsoft.UI.Xaml.Automation.Provider;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Controls.Primitives;
using Microsoft.UI.Xaml.Media;

namespace Janus.Driver;

/// <summary>The buttons on screen by the name assistive technology reads for them, and a click on one as that technology makes it: a button without a name cannot be
/// clicked by a test either.</summary>
internal static class Buttons
{
    /// <summary>What is on screen: the window's page, and what is open over it; under an editor nothing can be reached.</summary>
    public static IEnumerable<DependencyObject> Everything(MainWindow window) =>
        VisualTreeHelper.GetOpenPopupsForXamlRoot(window.Page.XamlRoot).SelectMany(p => Under(p.Child)).Concat(Under(window.Front));

    public static IEnumerable<DependencyObject> Everything(DependencyObject inside) => Under(inside);

    private static IEnumerable<DependencyObject> Under(DependencyObject? of)
    {
        if (of is null or UIElement { Visibility: Visibility.Collapsed }) yield break;
        yield return of;
        for (var i = 0; i < VisualTreeHelper.GetChildrenCount(of); i++)
            foreach (var inside in Under(VisualTreeHelper.GetChild(of, i))) yield return inside;
    }

    /// <summary>Buttons, and the rows of an open menu.</summary>
    private static IEnumerable<(string Name, Control Button)> All(MainWindow window) =>
        Everything(window).OfType<Control>().Where(b => b is ButtonBase or MenuFlyoutItem or MenuFlyoutSubItem or ToggleSwitch && b.IsEnabled).Select(b => (Name(b), b)).Where(b => b.Item1.Length > 0);

    private static string Name(Control b) => AutomationProperties.GetName(b) is { Length: > 0 } name ? name : b is MenuFlyoutItem item ? item.Text : b is MenuFlyoutSubItem more ? more.Text : (b as ButtonBase)?.Content as string ?? "";

    public static IEnumerable<string> Labels(MainWindow window) => All(window).Select(b => b.Name).Distinct().Order(StringComparer.Ordinal);

    /// <summary>The words on screen, in the order they are drawn.</summary>
    public static IEnumerable<string> Texts(MainWindow window) => Everything(window).OfType<TextBlock>().Select(t => t.Text.Trim()).Where(t => t.Length > 0 && t[0] is < '\uE000' or > '\uF8FF');

    /// <summary>Clicks the button named <paramref name="label"/>, once there is one (up to two seconds).</summary>
    public static async Task Click(MainWindow window, string label)
    {
        for (var i = 0; i < 20; i++)
        {
            if (All(window).FirstOrDefault(b => b.Name == label).Button is { } button)
            {
                var peer = FrameworkElementAutomationPeer.CreatePeerForElement(button);
                if (peer.GetPattern(PatternInterface.Invoke) is IInvokeProvider invoke) invoke.Invoke();
                else if (peer.GetPattern(PatternInterface.SelectionItem) is ISelectionItemProvider choice) choice.Select();
                else if (peer.GetPattern(PatternInterface.Toggle) is IToggleProvider toggle) toggle.Toggle();
                else if (peer.GetPattern(PatternInterface.ExpandCollapse) is IExpandCollapseProvider menu) menu.Expand();
                else throw new InvalidOperationException($"「{label}」 cannot be clicked: {peer.GetType().Name}");
                return;
            }
            await Task.Delay(100);
        }
        throw new InvalidOperationException($"no button 「{label}」 on screen");
    }
}
