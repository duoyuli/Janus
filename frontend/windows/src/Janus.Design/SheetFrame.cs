using Janus.Base;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Automation.Peers;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Input;
using Microsoft.UI.Xaml.Media;
using Windows.System;

namespace Janus.Design;

/// <summary>
/// Every editor over the window looks and closes the same way: a title with at most a line under it, the form scrolling between two hairlines, and one footer with what
/// removes the thing at its start and 取消 (Esc) and the main action (Enter) at its end. An editor derives from it, sets `Form`, and keeps `Dirty` and `Blocked` as what is
/// written in it changes. What went wrong in it shows over the end of the form.
/// </summary>
// @project-doc docs/architecture/20261227-windows_app.md#windows_ui
public abstract partial class SheetFrame : View
{
    private const double Side = 20;

    private readonly ISheetHost host;
    private readonly Func<Task> act;
    private readonly Border form = new() { Padding = new(Side) }, told = new() { VerticalAlignment = VerticalAlignment.Bottom, Margin = new(12) };
    private readonly Grid foot = new() { ColumnSpacing = 10, Padding = new(Side, 14, Side, 14) };
    private readonly StackPanel start = Parts.Line(10);
    private readonly TextBlock heading = Parts.Heading(Parts.Text("", Face.PaneTitle));
    private readonly Border trail = new();
    private readonly Button main, cancel;
    private Button? remove, second;
    private bool busy;

    /// <param name="primary">What the main action is called; <paramref name="act"/> does it, and closes the sheet when it worked.</param>
    /// <param name="width">How wide it is, where the window has the room.</param>
    protected SheetFrame(ISheetHost host, string title, string primary, Func<Task> act, string subtitle = "", UIElement? lead = null, UIElement? trail = null, double width = 560)
    {
        (this.host, this.act) = (host, act);
        (MaxWidth, Margin, VerticalAlignment, TabFocusNavigation) = (width, new(24), VerticalAlignment.Center, KeyboardNavigationMode.Cycle);
        Title = title;
        Trail = trail;
        cancel = Parts.Plain(L.Text("取消"), () => _ = Cancel());
        main = Parts.Primary(primary, () => _ = Act());
        var head = Parts.Row(12, 1, lead, Parts.Column(3, heading, subtitle.Length == 0 ? null : Parts.Text(subtitle, Face.Note, Theme.Dim, wrap: true)), this.trail);
        head.Padding = new(Side, 18, Side, 14);
        var middle = new Grid
        {
            BorderBrush = Theme.Line, BorderThickness = new(0, 1, 0, 1),
            Children = { new ScrollViewer { Content = form, HorizontalScrollBarVisibility = ScrollBarVisibility.Disabled }, told },
        };
        // The end of the form stays in reach under what is said over it.
        told.SizeChanged += (_, e) => form.Padding = new(Side, Side, Side, Side + (e.NewSize.Height > 0 ? e.NewSize.Height + 12 : 0));
        for (var i = 0; i < 4; i++) foot.ColumnDefinitions.Add(new() { Width = i == 0 ? new(1, GridUnitType.Star) : GridLength.Auto });
        foot.Children.Add(start);
        Foot(cancel, 1);
        Foot(main, 3);
        var all = new Grid { Background = Theme.Pane, CornerRadius = Radius.Pane, BorderBrush = Theme.Line2, BorderThickness = new(1) };
        foreach (var (part, height) in new (FrameworkElement, GridLength)[] { (head, GridLength.Auto), (middle, new(1, GridUnitType.Star)), (foot, GridLength.Auto) })
        {
            Grid.SetRow(part, all.RowDefinitions.Count);
            all.RowDefinitions.Add(new() { Height = height });
            all.Children.Add(part);
        }
        Content = all;
        KeyDown += OnKey;
        Loaded += (_, _) =>
        {
            TakeFocus();
            FocusManager.LostFocus += Moved;
        };
        Unloaded += (_, _) => FocusManager.LostFocus -= Moved;
        Primary = primary;
    }

    /// <summary>What it is about, over the form.</summary>
    protected string Title
    {
        set
        {
            heading.Text = value;
            Parts.Named(this, value);
        }
    }

    /// <summary>What stands at the end of the title's line.</summary>
    protected UIElement? Trail
    {
        set => trail.Child = value;
    }

    /// <summary>What the main action is called now.</summary>
    protected string Primary
    {
        get;
        set
        {
            field = value;
            Parts.Named(main, value);
            Lay();
        }
    }

    /// <summary>The form.</summary>
    protected UIElement? Form
    {
        get => form.Child;
        set => form.Child = value;
    }

    /// <summary>What the app tells while the sheet covers the window; the shell puts it there.</summary>
    public UIElement? Told
    {
        get => told.Child;
        set => told.Child = value;
    }

    /// <summary>What closing it without the main action is called, where 取消 says it wrong.</summary>
    protected string CancelLabel
    {
        init
        {
            cancel.Content = value;
            Parts.Named(cancel, value);
        }
    }

    /// <summary>Something was changed: closing asks first.</summary>
    protected bool Dirty { get; set; }

    /// <summary>What the main action says while it runs.</summary>
    protected string Meanwhile { get; init; } = L.Text("正在保存…");

    /// <summary>It can be closed while something of it runs, which is then given up.</summary>
    protected bool Leaves { get; init; }

    /// <summary>Why the main action cannot run yet; null when it can.</summary>
    protected string? Blocked
    {
        get;
        set
        {
            field = value;
            Lay();
        }
    }

    /// <summary>What removes the thing, at the start of the footer; it asks by itself.</summary>
    protected void Remove(string label, Func<Task> run) => start.Children.Insert(0, remove = Parts.Danger(label, () => _ = Do(run)));

    /// <summary>What else can be done with the thing, at the start of the footer after what removes it.</summary>
    protected void Also(UIElement part) => start.Children.Add(part);

    /// <summary>A second way to finish, beside the main one.</summary>
    protected void Second(string label, Func<Task> run) => Foot(second = Parts.Plain(label, () => _ = Do(run)), 2);

    /// <summary>There is nothing to change in it, so nothing to take back: only the main action, which closes it.</summary>
    protected void OnlyReads() => cancel.Visibility = Visibility.Collapsed;

    /// <summary>取消 and Esc.</summary>
    public async Task Cancel()
    {
        if (busy && !Leaves || Dirty && !await host.MayDiscard()) return;
        host.CloseSheet();
    }

    private Task Act() => Blocked is null ? Do(act) : Task.CompletedTask;

    /// <summary>One at a time; meanwhile the buttons take nothing.</summary>
    protected async Task Do(Func<Task> run)
    {
        if (busy) return;
        var used = FocusManager.GetFocusedElement(XamlRoot) as Control;
        busy = true;
        host.ClearSheetProblems();
        Lay();
        try { await run(); }
        finally
        {
            busy = false;
            Lay();
            DispatcherQueue.TryEnqueue(() => Return(used));
        }
    }

    private void Lay()
    {
        main.Content = busy ? Meanwhile : Primary;
        main.IsEnabled = !busy && Blocked is null;
        cancel.IsEnabled = !busy || Leaves;
        if (second is not null) second.IsEnabled = main.IsEnabled;
        if (remove is not null) remove.IsEnabled = !busy;
        // A button that takes no click shows no tip: the footer says why.
        ToolTipService.SetToolTip(foot, Blocked);
        AutomationProperties.SetHelpText(main, Blocked ?? "");
    }

    private void Foot(Button button, int column)
    {
        Grid.SetColumn(button, column);
        foot.Children.Insert(Math.Min(column, foot.Children.Count), button);
    }

    private void OnKey(object sender, KeyRoutedEventArgs e)
    {
        if (e.Key is not (VirtualKey.Escape or VirtualKey.Enter)) return;
        e.Handled = true;
        _ = e.Key == VirtualKey.Escape ? Cancel() : Act();
    }

    private void TakeFocus()
    {
        var first = Form is null ? null : FocusManager.FindFirstFocusableElement(Form);
        ((first as Control) ?? (main.IsEnabled ? main : cancel)).Focus(FocusState.Programmatic);
    }

    /// <summary>What had the keyboard went or takes nothing any more, and the system gave it to what comes next: 取消, or the page the sheet covers. It goes to what the sheet is at instead.</summary>
    private void Moved(object? sender, FocusManagerLostFocusEventArgs e) => DispatcherQueue.TryEnqueue(() =>
    {
        if (!IsLoaded) return;
        var now = FocusManager.GetFocusedElement(XamlRoot) as DependencyObject;
        var lost = e.OldFocusedElement is Control had && !Takes(had);
        if (lost && (now is null || now == cancel) || Covered(now)) TakeFocus();
    });

    /// <summary>The keyboard left <paramref name="used"/> while the sheet took nothing: it comes back, or goes to the start of the form when that is another one now.</summary>
    private void Return(Control? used)
    {
        if (!IsLoaded || used is null || used == cancel) return;
        var now = FocusManager.GetFocusedElement(XamlRoot);
        if (now is not null && !ReferenceEquals(now, cancel)) return;
        if (!Takes(used) || !used.Focus(FocusState.Programmatic)) TakeFocus();
    }

    private static bool Takes(Control control) => control is { IsLoaded: true, IsEnabled: true, Visibility: Visibility.Visible };

    /// <summary>In the page under the sheet; a menu or a question over it is not.</summary>
    private bool Covered(DependencyObject? at)
    {
        for (; at is not null && at != this; at = VisualTreeHelper.GetParent(at))
            if (at == XamlRoot.Content) return true;
        return false;
    }

    protected override AutomationPeer OnCreateAutomationPeer() => new Peer(this);

    private sealed partial class Peer(SheetFrame sheet) : FrameworkElementAutomationPeer(sheet)
    {
        protected override AutomationControlType GetAutomationControlTypeCore() => AutomationControlType.Window;
        protected override bool IsDialogCore() => true;
    }
}
