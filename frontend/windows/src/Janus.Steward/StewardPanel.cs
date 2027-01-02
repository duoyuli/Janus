using Janus.Base;
using Janus.Design;
using Janus.State;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;

namespace Janus.Steward;

/// <summary>The panel beside the conversation: its tabs, a way to give it the page or close it, and the tab shown.</summary>
internal sealed partial class StewardPanel : View
{
    /// <summary>More rows than a tab has room for in most windows.</summary>
    internal const int InView = 14;

    private readonly StewardStore store;
    private readonly Beside beside;
    private readonly Segmented<StewardTab> tabs;
    private readonly KeyedPanel full = new();
    private readonly Border page = new();
    private StewardTab? shown;

    /// <param name="needs">Told how wide the panel is with every tab in sight.</param>
    public StewardPanel(StewardStore store, Beside beside, Action<double> needs)
    {
        (this.store, this.beside) = (store, beside);
        tabs = new(L.Text("管家"), [(StewardTab.Today, L.Text("今天")), (StewardTab.FollowUps, L.Text("跟进")), (StewardTab.Briefs, L.Text("简报")), (StewardTab.Wiki, "Wiki"), (StewardTab.Sources, L.Text("信息源")), (StewardTab.Activity, L.Text("记录"))], StewardTab.Today, tab => store.Tab = tab, side: 7);
        // More of them than a narrow panel has room for, they scroll.
        var across = new Sideways(tabs).View;
        across.SizeChanged += (_, _) => tabs.Reveal();
        var close = Parts.Symbol(Icon.Close, L.Text("关上右边一栏"), () => store.Tab = null);
        var bar = Parts.Row(4, 0, across, full, close);
        bar.Padding = new(8, 6, 8, 6);
        // Beside them the two buttons, the gaps, the room at the ends and the line at its left.
        tabs.SizeChanged += (_, e) => needs(Math.Ceiling(e.NewSize.Width + full.ActualWidth + close.ActualWidth + 2 * bar.ColumnSpacing + bar.Padding.Left + bar.Padding.Right + 1));
        var head = new Border { Child = bar, BorderBrush = Theme.Line, BorderThickness = new(0, 0, 0, 1) };
        Grid.SetRow(page, 1);
        var foot = Parts.Middle(new Border { Child = new PickBar(store), Padding = new(16, 0, 16, 12) }, PanelRoom.Text + 32);
        Grid.SetRow(foot, 2);
        Content = new Grid { RowDefinitions = { new() { Height = GridLength.Auto }, new(), new() { Height = GridLength.Auto } }, Children = { head, page, foot } };
        Watch(store, Draw, nameof(StewardStore.Tab), nameof(StewardStore.Full));
    }

    private void Draw()
    {
        if (store.Tab is not { } tab) return;
        tabs.Show(tab);
        // The one pressed keeps the keyboard, under its new name.
        var pressed = full.Of("full") is Button { FocusState: not FocusState.Unfocused };
        full.Show([new("full", store.Full, () => PanelBeside.FullButton(store.Full, whole => store.Full = whole))]);
        if (pressed) (full.Of("full") as Button)?.Focus(FocusState.Programmatic);
        if (shown == tab) return;
        shown = tab;
        DispatcherQueue.TryEnqueue(() => tabs.Reveal());
        // Each tab starts at its own top.
        var column = new Border { Child = Page(tab), Padding = new(16, 14, 16, 24) };
        page.Child = new ScrollViewer { Content = Parts.Middle(column, PanelRoom.Text + 32), HorizontalScrollMode = ScrollMode.Disabled, HorizontalScrollBarVisibility = ScrollBarVisibility.Disabled };
    }

    private UIElement Page(StewardTab tab) => tab switch
    {
        StewardTab.Today => new StewardToday(store),
        StewardTab.FollowUps => new StewardFollowUps(store),
        StewardTab.Briefs => new StewardBriefs(store, beside),
        StewardTab.Wiki => new StewardWiki(store),
        StewardTab.Sources => new StewardSources(store),
        _ => new StewardActivity(store),
    };
}
