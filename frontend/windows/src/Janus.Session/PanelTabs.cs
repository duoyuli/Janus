using Janus.Base;
using Janus.Design;
using Janus.State;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Automation.Peers;
using Microsoft.UI.Xaml.Automation.Provider;
using Microsoft.UI.Xaml.Controls;

namespace Janus.Session;

/// <summary>The panel beside a conversation: a row of tabs, and under it what the open one shows. What someone did is a tab too, once it was opened.</summary>
public sealed partial class PanelTabs : View
{
    private readonly SidePanel panel, frame;
    private readonly IReadOnlyList<(PanelTab Tab, string Title)> always;
    private readonly Func<PanelTab, string> name;
    private readonly Func<PanelTab, UIElement> make;
    private readonly KeyedPanel tabs = new() { Orientation = Orientation.Horizontal, Spacing = 2 }, tools = new() { Orientation = Orientation.Horizontal, Spacing = 2 };
    private readonly Border shows = new();
    private PanelTab? shown;

    /// <param name="frame">The page's own panel, which <paramref name="panel"/> is in: the same but for a record in another's.</param>
    /// <param name="always">The tabs that are always there, with their titles.</param>
    /// <param name="name">What the tab of a piece of work or of a person, or one that is only there while it is open, is called.</param>
    /// <param name="make">What a tab shows, made when it is opened.</param>
    public PanelTabs(SidePanel panel, SidePanel frame, IReadOnlyList<(PanelTab Tab, string Title)> always, Func<PanelTab, string> name, Func<PanelTab, UIElement> make)
    {
        (this.panel, this.frame, this.always, this.name, this.make) = (panel, frame, always, name, make);
        var row = Parts.Row(4, 0, tabs, tools);
        var line = new Border { Child = row, Padding = new(8, 6, 8, 6), BorderBrush = Theme.Line, BorderThickness = new(0, 0, 0, 1) };
        var page = new Grid { RowDefinitions = { new() { Height = GridLength.Auto }, new() } };
        Grid.SetRow(shows, 1);
        page.Children.Add(line);
        page.Children.Add(shows);
        Content = page;
        Watch(panel, Draw);
        if (frame != panel) Watch(frame, Draw, nameof(SidePanel.Full));
    }

    /// <summary>What a tab shows as text, scrolling inside the panel.</summary>
    public static ScrollViewer Scroll(FrameworkElement content)
    {
        content.Margin = new(16, 14, 16, 24);
        return new() { Content = Parts.Middle(content, PanelRoom.Text), HorizontalScrollMode = ScrollMode.Disabled, HorizontalScrollBarVisibility = ScrollBarVisibility.Disabled };
    }

    private void Draw()
    {
        // While it closes nothing of it changes.
        if (panel.Open is not { } open) return;
        IEnumerable<(PanelTab Tab, string Title)> all = always;
        if (panel.Focus is { } focus) all = all.Prepend((focus, name(focus)));
        if (panel.Home is { } home) all = all.Prepend((home, name(home)));
        if (open is PanelTab.Subagent did) all = all.Concat(did.Way.Select(s => ((PanelTab)s, name(s))));
        else if (all.All(t => t.Tab != open)) all = all.Append((open, name(open)));
        tabs.Show(all.Select(t => new Keyed($"{t.Tab}", (t, t.Tab == open), () => new Tab(t.Title, t.Tab == open, () => panel.Show(t.Tab)))));
        tools.Show([
            new("full", frame.Full, () => PanelBeside.FullButton(frame.Full, on => frame.Full = on)),
            new("close", null, () => Parts.Symbol(Icon.Close, L.Text("关闭面板"), frame.Close, size: 11)),
        ]);
        if (shown == open) return;
        shown = open;
        shows.Child = make(open);
    }

    private sealed partial class Tab : Button
    {
        private readonly bool on;

        public Tab(string title, bool on, Action open)
        {
            this.on = on;
            var words = Parts.Text(title, on ? Face.NoteStrong : Face.Note, on ? Theme.Ink : Theme.Dim);
            words.MaxWidth = 160;
            (Content, Padding, MinHeight, MinWidth, CornerRadius) = (words, new(10, 3, 10, 4), 28, 0, Radius.Control);
            Parts.Paint(this, on ? Theme.Up2 : Theme.Clear, on ? Theme.Up2 : Theme.Over, on ? Theme.Up2 : Theme.Pressed, Theme.Ink, Theme.Clear);
            Parts.Named(this, title);
            Click += (_, _) => open();
        }

        protected override AutomationPeer OnCreateAutomationPeer() => new Peer(this);

        private sealed partial class Peer(Tab tab) : ButtonAutomationPeer(tab), ISelectionItemProvider
        {
            protected override AutomationControlType GetAutomationControlTypeCore() => AutomationControlType.TabItem;
            protected override object? GetPatternCore(PatternInterface patternInterface) => patternInterface == PatternInterface.SelectionItem ? this : base.GetPatternCore(patternInterface);
            public bool IsSelected => tab.on;
            public IRawElementProviderSimple? SelectionContainer => null;
            public void Select() => Invoke();
            public void AddToSelection() => Invoke();
            public void RemoveFromSelection() => throw new InvalidOperationException("one is always open");
        }
    }
}
