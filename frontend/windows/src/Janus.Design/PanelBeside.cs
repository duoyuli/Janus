using Janus.Base;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Input;
using Microsoft.UI.Xaml.Media;

namespace Janus.Design;

/// <summary>A conversation with a panel beside it. In a narrow page the panel lies over the conversation; full it takes the whole page. The conversation is
/// never made again: where it was scrolled to and what is written in it stay, and while it is covered neither the pointer nor the keys reach it.</summary>
public sealed partial class PanelBeside : UserControl
{
    private readonly UIElement main;
    private readonly ColumnDefinition side = new() { Width = GridLength.Auto };
    private readonly Border panel = new() { HorizontalAlignment = HorizontalAlignment.Right, Visibility = Visibility.Collapsed, BorderBrush = Theme.Line, Background = Theme.Pane };
    private bool full;
    /// <summary>What had the keyboard when the panel opened.</summary>
    private Control? before;

    public PanelBeside(UIElement main)
    {
        this.main = main;
        IsTabStop = false;
        var all = new Grid { ColumnDefinitions = { new() { Width = new(1, GridUnitType.Star) }, side }, Children = { main, panel } };
        Grid.SetColumnSpan(panel, 2);
        // Over the conversation it stands out by its shadow.
        panel.Shadow = new ThemeShadow();
        Content = all;
        SizeChanged += (_, _) => Lay();
    }

    /// <summary>The panel lies over the conversation: what it opens there is seen only once it is closed.</summary>
    public bool Narrow => PanelRoom.Narrow(ActualWidth);

    /// <summary>How wide the panel's own tabs need it; 0 for one that is as wide as the page gives.</summary>
    public double Fits
    {
        get;
        set
        {
            if (field == value) return;
            field = value;
            Lay();
        }
    }

    /// <summary>Show <paramref name="beside"/> next to the conversation, null for nothing; <paramref name="full"/> gives it the page.</summary>
    public void Show(UIElement? beside, bool full)
    {
        this.full = full;
        var had = panel.Child;
        var used = XamlRoot is { } at ? FocusManager.GetFocusedElement(at) as Control : null;
        if (had is null) before = used;
        var left = beside is null && used is not null && Under(used, had);
        Parts.Put(panel, beside);
        Lay();
        if (left) Back();
    }

    /// <summary>The keyboard was in the panel that closed: it goes back to where it was, or to where the person writes once that is gone.</summary>
    private void Back()
    {
        if (before is { IsLoaded: true } && before.Focus(FocusState.Programmatic)) return;
        (main.Descendant<TextBox>(_ => true) ?? FocusManager.FindFirstFocusableElement(main) as Control)?.Focus(FocusState.Programmatic);
    }

    private static bool Under(DependencyObject at, DependencyObject? of)
    {
        for (DependencyObject? up = at; up is not null; up = VisualTreeHelper.GetParent(up))
            if (ReferenceEquals(up, of)) return true;
        return false;
    }

    /// <summary>Gives the panel the page, or puts it back beside the conversation.</summary>
    public static Button FullButton(bool full, Action<bool> turned) =>
        Parts.Symbol(full ? Icon.Restore : Icon.Fill, full ? L.Text("还原，和对话并排") : L.Text("铺满页面，收起对话"), () => turned(!full));

    private void Lay()
    {
        var open = panel.Child is not null;
        var width = open ? PanelRoom.Side(ActualWidth, Fits) : 0;
        // Not before there is a width: laid out in none, a field of several lines would first show as tall as its words are there.
        panel.Visibility = open && ActualWidth > 0 ? Visibility.Visible : Visibility.Collapsed;
        main.Visibility = open && full ? Visibility.Collapsed : Visibility.Visible;
        // Full it is as wide as the page by itself, without a width that is one size behind.
        (panel.Width, panel.HorizontalAlignment) = full ? (double.NaN, HorizontalAlignment.Stretch) : (width, HorizontalAlignment.Right);
        panel.BorderThickness = new(full ? 0 : 1, 0, 0, 0);
        panel.Translation = new(0, 0, Narrow && !full ? 24 : 0);
        side.Width = new(Narrow || full ? 0 : width);
    }
}
