using Janus.Shell;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Automation.Peers;
using Microsoft.UI.Xaml.Automation.Provider;
using Microsoft.UI.Xaml.Controls.Primitives;
using Microsoft.UI.Xaml.Media;

namespace Janus.Driver;

/// <summary>The buttons on screen by the name assistive technology reads for them, and a click on one as that technology makes it: a button without a name cannot be
/// clicked by a test either.</summary>
internal static class Buttons
{
    /// <summary>What is on screen: the window's page, and what is open over it.</summary>
    public static IEnumerable<DependencyObject> Everything(MainWindow window) =>
        VisualTreeHelper.GetOpenPopupsForXamlRoot(window.Page.XamlRoot).SelectMany(p => Under(p.Child)).Concat(Under(window.Page));

    private static IEnumerable<DependencyObject> Under(DependencyObject? of)
    {
        if (of is null or UIElement { Visibility: Visibility.Collapsed }) yield break;
        yield return of;
        for (var i = 0; i < VisualTreeHelper.GetChildrenCount(of); i++)
            foreach (var inside in Under(VisualTreeHelper.GetChild(of, i))) yield return inside;
    }

    private static IEnumerable<(string Name, ButtonBase Button)> All(MainWindow window) =>
        Everything(window).OfType<ButtonBase>().Where(b => b.IsEnabled).Select(b => (Name(b), b)).Where(b => b.Item1.Length > 0);

    private static string Name(ButtonBase b) => AutomationProperties.GetName(b) is { Length: > 0 } name ? name : b.Content as string ?? "";

    public static IEnumerable<string> Labels(MainWindow window) => All(window).Select(b => b.Name).Distinct().Order(StringComparer.Ordinal);

    /// <summary>Clicks the button named <paramref name="label"/>, once there is one (up to two seconds).</summary>
    public static async Task Click(MainWindow window, string label)
    {
        for (var i = 0; i < 20; i++)
        {
            if (All(window).FirstOrDefault(b => b.Name == label).Button is { } button)
            {
                switch (FrameworkElementAutomationPeer.CreatePeerForElement(button))
                {
                    case IInvokeProvider invoke: invoke.Invoke(); break;
                    case IToggleProvider toggle: toggle.Toggle(); break;
                    case var peer: throw new InvalidOperationException($"「{label}」 cannot be clicked: {peer?.GetType().Name}");
                }
                return;
            }
            await Task.Delay(100);
        }
        throw new InvalidOperationException($"no button 「{label}」 on screen");
    }
}
