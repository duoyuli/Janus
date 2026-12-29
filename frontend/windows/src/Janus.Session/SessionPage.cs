using Janus.Base;
using Janus.Design;
using Janus.Review;
using Janus.State;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Input;
using Windows.System;

namespace Janus.Session;

/// <summary>What a page puts round its conversation.</summary>
public sealed record Around
{
    /// <summary>Between the title and the conversation: a team's timeline.</summary>
    public UIElement? Above { get; init; }
    /// <summary>Who hears what is written in the conversation, said beside where it is written; null where that is plain.</summary>
    public Func<string?>? Note { get; init; }
    /// <summary>At the end of the title's row, before the panel's buttons.</summary>
    public UIElement? Tools { get; init; }
    /// <summary>The tabs the panel always has between the changes and the files, each with a button in the title's row.</summary>
    public IReadOnlyList<(PanelTab Tab, string Title, Icon Icon)> Tabs { get; init; } = [];
    /// <summary>What the tab of a person or of a piece of work is called.</summary>
    public Func<PanelTab, string> Name { get; init; } = _ => "";
    /// <summary>What a tab shows that is not one every record has.</summary>
    public Func<PanelTab, UIElement> Pane { get; init; } = tab => throw new ArgumentOutOfRangeException(nameof(tab), tab, "no such tab here");
}

/// <summary>The page of a task or a chat, the same for both: what it is called and how it stands, the conversation and where to write in it, and beside it the panel.</summary>
public sealed partial class SessionPage : View
{
    private readonly RecordModel run;
    private readonly Around around;
    private readonly SideWindows windows;
    private readonly IReadOnlyList<(PanelTab Tab, string Title, Icon Icon)> always;
    private readonly KeyedPanel toggles = new() { Orientation = Orientation.Horizontal, Spacing = 2 };
    private readonly Border middle = new();
    private readonly ConversationView lead;
    private readonly PanelBeside beside;
    private PanelTabs? tabs;

    /// <param name="windows">Where documents open, and a diff by itself.</param>
    public SessionPage(RecordModel run, AppServices services, SideWindows windows, Around? around = null)
    {
        (this.run, this.around, this.windows) = (run, around ??= new(), windows);
        always = [(new PanelTab.Changes(), L.Text("改动"), Icon.Changes), .. around.Tabs, (new PanelTab.Files(), L.Text("产出"), Icon.Files)];
        lead = new(run, run.Lead, services, windows, focus: true, around.Note ?? (() => run.View.CopyNote));
        beside = new(middle);
        var page = new Grid { RowDefinitions = { new() { Height = GridLength.Auto }, new() { Height = GridLength.Auto }, new() } };
        foreach (var (part, row) in new (UIElement?, int)[] { (new SessionBar(run, around.Tools, toggles), 0), (around.Above, 1), (beside, 2) })
        {
            if (part is null) continue;
            Grid.SetRow((FrameworkElement)part, row);
            page.Children.Add(part);
        }
        Content = page;
        Watch(run, Draw, nameof(RecordModel.Loaded), nameof(RecordModel.Failure));
        beside.SizeChanged += (_, _) => run.Panel.Covers = beside.Narrow;
        Watch(run.Panel, DrawPanel);
        var leave = new KeyboardAccelerator { Key = VirtualKey.Escape };
        leave.Invoked += (_, e) => e.Handled = Leave();
        KeyboardAccelerators.Add(leave);
        KeyboardAcceleratorPlacementMode = KeyboardAcceleratorPlacementMode.Hidden;
    }

    public Transcript Transcript => lead.Transcript;

    /// <summary>Esc: back from an earlier moment first, then out of the panel.</summary>
    private bool Leave()
    {
        if (run.Replay is null) return run.Panel.Leave();
        run.GoTo(null);
        return true;
    }

    private void Draw()
    {
        var failure = run.Failure;
        if (run.Loaded || failure is null) middle.Child = run.Loaded ? lead : null;
        else
        {
            var said = ProblemView.Note(failure, run.Root, run.Reread);
            (said.MaxWidth, said.VerticalAlignment, said.HorizontalAlignment) = (480, VerticalAlignment.Center, HorizontalAlignment.Center);
            middle.Child = said;
        }
    }

    private void DrawPanel()
    {
        var panel = run.Panel;
        toggles.Show(always.Select(t => new Keyed(t.Title, panel.Open == t.Tab, () =>
        {
            var on = panel.Open == t.Tab;
            var toggle = Parts.Symbol(t.Icon, t.Title, () => panel.Toggle(t.Tab), on ? Theme.Ink : Theme.Dim);
            if (on) Parts.Paint(toggle, Theme.Picked, Theme.Picked, Theme.Picked, Theme.Ink, Theme.Clear);
            return toggle;
        })));
        // Made again when it is opened again: what it held (a draft, what is open in it) the record keeps.
        if (panel.Open is null) tabs = null;
        else tabs ??= new(panel, [.. always.Select(t => (t.Tab, t.Title))], around.Name, Pane);
        beside.Show(tabs, panel.Full);
    }

    private UIElement Pane(PanelTab tab) => tab switch
    {
        PanelTab.Changes => new ChangesPane(run.Reviews, windows, run.View.Chat),
        PanelTab.Files => new FilesPane(run, windows),
        _ => around.Pane(tab),
    };
}
