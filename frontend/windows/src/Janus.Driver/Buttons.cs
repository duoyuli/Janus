using Janus.Base;
using Janus.Design;
using Janus.Review;
using Janus.Shell;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Automation.Peers;
using Microsoft.UI.Xaml.Automation.Provider;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Controls.Primitives;
using Microsoft.UI.Xaml.Documents;
using Microsoft.UI.Xaml.Media;

namespace Janus.Driver;

/// <summary>The buttons on screen by the name assistive technology reads for them, and a click on one as that technology makes it: a button without a name cannot be
/// clicked by a test either.</summary>
internal static class Buttons
{
    /// <summary>What is on screen: the window's page, and what is open over it; under an editor nothing can be reached.</summary>
    public static IEnumerable<DependencyObject> Everything(MainWindow window) =>
        (window.Page.XamlRoot is { } root ? VisualTreeHelper.GetOpenPopupsForXamlRoot(root) : []).SelectMany(p => Under(p.Child)).Concat(Under(window.Front));

    public static IEnumerable<DependencyObject> Everything(DependencyObject inside) => Under(inside);

    /// <summary>The same of a window of its own, whose page is <paramref name="page"/>, with the menu open over it.</summary>
    private static IEnumerable<DependencyObject> Over(FrameworkElement page) => VisualTreeHelper.GetOpenPopupsForXamlRoot(page.XamlRoot).SelectMany(p => Under(p.Child)).Concat(Under(page));

    private static IEnumerable<DependencyObject> Under(DependencyObject? of)
    {
        if (of is null or UIElement { Visibility: Visibility.Collapsed }) yield break;
        yield return of;
        for (var i = 0; i < VisualTreeHelper.GetChildrenCount(of); i++)
            foreach (var inside in Under(VisualTreeHelper.GetChild(of, i))) yield return inside;
    }

    /// <summary>Buttons, and the rows of an open menu.</summary>
    private static IEnumerable<(string Name, Control Button)> All(IEnumerable<DependencyObject> of) =>
        of.OfType<Control>().Where(b => b is ButtonBase or MenuFlyoutItem or MenuFlyoutSubItem or ToggleSwitch && b.IsEnabled).Select(b => (Name(b), b)).Where(b => b.Item1.Length > 0);

    /// <summary>The name given to it, else the words on it: the buttons of a dialog of WinUI have only those.</summary>
    public static string Name(Control b) => AutomationProperties.GetName(b) is { Length: > 0 } name ? name : b is MenuFlyoutItem item ? item.Text : b is MenuFlyoutSubItem more ? more.Text : (b as ButtonBase)?.Content as string ?? "";

    public static IEnumerable<string> Labels(MainWindow window) => Labels(Everything(window));

    public static IEnumerable<string> Labels(FrameworkElement page) => Labels(Over(page));

    private static IEnumerable<string> Labels(IEnumerable<DependencyObject> of) => All(of).Select(b => b.Name).Distinct().Order(StringComparer.Ordinal);

    /// <summary>The switches that are on, and the marked line of a menu that is open.</summary>
    public static IEnumerable<string> On(MainWindow window) => All(Everything(window)).Where(b => b.Button is ToggleSwitch { IsOn: true } or RadioMenuFlyoutItem { IsChecked: true }).Select(b => b.Name);

    /// <summary>The words on screen, in the order they are drawn.</summary>
    public static IEnumerable<string> Texts(MainWindow window) => Texts(Everything(window));

    public static IEnumerable<string> Texts(DependencyObject inside) => Texts(Under(inside));

    private static IEnumerable<string> Texts(IEnumerable<DependencyObject> of) => of.OfType<TextBlock>().Select(t => t.Text.Trim()).Where(t => t.Length > 0 && t[0] is < '\uE000' or > '\uF8FF');

    /// <summary>The named controls <paramref name="page"/> shows the whole of: nothing that scrolls cuts them.</summary>
    public static IEnumerable<string> Whole(FrameworkElement page) =>
        Everything(page).OfType<Control>().Where(c => AutomationProperties.GetName(c).Length > 0 && Fits(c, page)).Select(AutomationProperties.GetName).Distinct();

    private static bool Fits(FrameworkElement control, FrameworkElement page)
    {
        for (var at = VisualTreeHelper.GetParent(control); at is not null; at = VisualTreeHelper.GetParent(at))
        {
            if (at is ScrollViewer view && !Within(view)) return false;
            if (at == page) return Within(page);
        }
        return false;

        bool Within(FrameworkElement place)
        {
            var r = control.TransformToVisual(place).TransformBounds(new(0, 0, control.ActualWidth, control.ActualHeight));
            return r.Top >= -1 && r.Bottom <= place.ActualHeight + 1;
        }
    }

    /// <summary>What each request over a composer shows of its words without scrolling: its title, how many of the lines under it, how many there are, how many are cut through, and what is read whole; and its buttons that show whole.</summary>
    public static IEnumerable<Json> Asking(FrameworkElement page)
    {
        foreach (var card in Everything(page).OfType<RequestCard>().Where(c => c.Docked))
        {
            var (said, title) = card.Words;
            var (top, bottom) = (0.0, page.ActualHeight);
            for (var at = VisualTreeHelper.GetParent(said); at is not null && at != page; at = VisualTreeHelper.GetParent(at))
            {
                if (at is not ScrollViewer view) continue;
                var y = view.TransformToVisual(page).TransformPoint(default).Y;
                (top, bottom) = (Math.Max(top, y), Math.Min(bottom, y + view.ActualHeight));
            }
            var under = title.TransformToVisual(page).TransformPoint(new(0, title.ActualSize.Y)).Y;
            var lines = TextLines.In(said, page, double.PositiveInfinity);
            bool Seen((double Top, double Bottom) l) => l.Top >= top - 1 && l.Bottom <= bottom + 1;
            var (titled, rest) = (lines.Where(l => l.Bottom <= under + 1 && l.Bottom > under - title.ActualSize.Y + 1).ToList(), lines.Where(l => l.Top >= under - 1).ToList());
            yield return Json.Of(("title", titled.Count > 0 && titled.All(Seen)), ("lines", rest.Count(Seen)), ("of", rest.Count),
                ("cut", lines.Count(l => !Seen(l) && l.Bottom > top + 1 && l.Top < bottom - 1)),
                ("read", Json.List(Everything(said).OfType<TextBlock>().Where(t => t.ActualHeight > 0 && TextLines.In(t, page, double.PositiveInfinity).TrueForAll(Seen)).Select(t => (Json)t.Text))),
                ("whole", Json.List(Everything(card).OfType<ButtonBase>().Where(b => Fits(b, page)).Select(b => (Json)Name(b)))));
        }
    }

    /// <summary>Scrolls the control named <paramref name="label"/>, or else the words, to the foot of what shows it, for a picture of what is around it.</summary>
    public static void Bring(MainWindow window, string label) =>
        (Everything(window).OfType<Control>().FirstOrDefault(c => AutomationProperties.GetName(c) == label) ?? (UIElement?)Everything(window).OfType<TextBlock>().FirstOrDefault(t => t.Text == label) ?? throw new InvalidOperationException($"no 「{label}」 on screen"))
            .StartBringIntoView(new() { AnimationDesired = false, VerticalAlignmentRatio = 1 });

    /// <summary>The words and the buttons that reach over an edge of what they are in and cannot be scrolled to: the person sees them cut off, or not at all.</summary>
    public static IEnumerable<string> Beyond(MainWindow window) =>
        Under(window.Front).OfType<FrameworkElement>().Where(e => e.ActualWidth > 0 && Cut(e, window.Page)).Select(e => e is TextBlock text ? text.Text.Trim() : e is ButtonBase or ToggleSwitch ? Name((Control)e) : "")
            .Where(name => name.Length > 0).Distinct();

    private static bool Cut(FrameworkElement e, FrameworkElement page)
    {
        var scrolls = false;
        for (var over = VisualTreeHelper.GetParent(e); over is not null; over = VisualTreeHelper.GetParent(over))
        {
            if (over is not ScrollViewer view) continue;
            scrolls |= view.VerticalScrollBarVisibility != ScrollBarVisibility.Disabled;
            if (view.HorizontalScrollBarVisibility != ScrollBarVisibility.Disabled) return false;
            if (Over(e, view)) return true;
        }
        return Over(e, page) || (!scrolls && Below(e, page));
    }

    /// <summary>By more than a rounding.</summary>
    private static bool Over(FrameworkElement e, FrameworkElement edge) =>
        e.TransformToVisual(edge).TransformBounds(new(0, 0, e.ActualWidth, e.ActualHeight)) is var at && (at.Left < -1 || at.Right > edge.ActualWidth + 1);

    private static bool Below(FrameworkElement e, FrameworkElement edge) =>
        e.TransformToVisual(edge).TransformBounds(new(0, 0, e.ActualWidth, e.ActualHeight)).Bottom > edge.ActualHeight + 1;

    /// <summary>Goes where the words <paramref name="said"/> in a text lead, with Enter: such a link has nothing assistive technology's click can be made with here.</summary>
    public static async Task Follow(MainWindow window, string said)
    {
        var link = Everything(window).OfType<TextBlock>().SelectMany(t => t.Inlines.OfType<Hyperlink>()).LastOrDefault(h => string.Concat(h.Inlines.OfType<Run>().Select(r => r.Text)) == said)
            ?? throw new InvalidOperationException($"no link 「{said}」 on screen");
        link.Focus(FocusState.Keyboard);
        await Task.Delay(50);
        await Hand.Press(window, 0x0D);
        await Task.Delay(300);
    }

    /// <summary>Clicks the button named <paramref name="label"/> with the mouse: what Windows shows for a mouse alone, or for a keyboard alone, `Click` cannot tell.</summary>
    public static Task ClickByMouse(MainWindow window, string label) =>
        Hand.Click(window, Shown(window, label));

    /// <summary>Puts the mouse's button down on the one named <paramref name="label"/>, for `Hand.Release` to let go.</summary>
    public static Task PressDown(MainWindow window, string label) => Hand.PressDown(window, Shown(window, label));

    /// <summary>Presses the button named <paramref name="label"/> and drags it <paramref name="down"/> pixels, still held.</summary>
    public static Task Drag(MainWindow window, string label, double down) => Hand.Drag(window, Shown(window, label), down);

    private static FrameworkElement Shown(MainWindow window, string label) =>
        All(Everything(window)).FirstOrDefault(b => b.Name == label).Button ?? throw new InvalidOperationException($"no button 「{label}」 on screen");

    /// <summary>Clicks the button named <paramref name="label"/>, once there is one (up to two seconds).</summary>
    public static Task Click(MainWindow window, string label) => Click(() => Everything(window), label);

    /// <summary>The same in a window of its own, whose page is <paramref name="page"/>.</summary>
    public static Task Click(FrameworkElement page, string label) => Click(() => Over(page), label);

    private static async Task Click(Func<IEnumerable<DependencyObject>> shown, string label)
    {
        var button = await Once(() => All(shown()).FirstOrDefault(b => b.Name == label).Button) ?? throw new InvalidOperationException($"no button 「{label}」 on screen");
        var peer = FrameworkElementAutomationPeer.CreatePeerForElement(button);
        if (peer.GetPattern(PatternInterface.Invoke) is IInvokeProvider invoke) invoke.Invoke();
        else if (peer.GetPattern(PatternInterface.SelectionItem) is ISelectionItemProvider choice) choice.Select();
        else if (peer.GetPattern(PatternInterface.Toggle) is IToggleProvider toggle) toggle.Toggle();
        else if (peer.GetPattern(PatternInterface.ExpandCollapse) is IExpandCollapseProvider menu) menu.Expand();
        else throw new InvalidOperationException($"「{label}」 cannot be clicked: {peer.GetType().Name}");
    }

    /// <summary>What <paramref name="find"/> finds, once there is any: the page draws what the command before opened a moment later. Null after two seconds without.</summary>
    public static async Task<Control?> Once(Func<Control?> find)
    {
        for (var i = 0; i < 20; i++)
        {
            if (find() is { } found) return found;
            await Task.Delay(100);
        }
        return null;
    }
}
