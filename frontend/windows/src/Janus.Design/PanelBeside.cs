using Janus.Base;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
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

    /// <summary>Show <paramref name="beside"/> next to the conversation, null for nothing; <paramref name="full"/> gives it the page.</summary>
    public void Show(UIElement? beside, bool full)
    {
        this.full = full;
        if (!ReferenceEquals(panel.Child, beside)) panel.Child = beside;
        Lay();
    }

    /// <summary>Gives the panel the page, or puts it back beside the conversation.</summary>
    public static Button FullButton(bool full, Action<bool> turned) =>
        Parts.Symbol(full ? Icon.Restore : Icon.Fill, full ? L.Text("还原，和对话并排") : L.Text("铺满页面，收起对话"), () => turned(!full));

    private void Lay()
    {
        var open = panel.Child is not null;
        var width = open ? PanelRoom.Side(ActualWidth) : 0;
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
