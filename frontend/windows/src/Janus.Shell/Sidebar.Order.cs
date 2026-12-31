using Janus.Base;
using Janus.Design;
using Janus.State;
using Microsoft.UI.Dispatching;
using Microsoft.UI.Input;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Automation.Peers;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Input;
using Microsoft.UI.Xaml.Media;
using Windows.Foundation;
using VirtualKey = Windows.System.VirtualKey;

namespace Janus.Shell;

/// <summary>The person puts the projects in another order (<see cref="ProjectMover"/>): dragged by their names, with Alt and the arrows, and back with Ctrl+Z.</summary>
internal sealed partial class Sidebar
{
    private ProjectMover Mover => stores.Mover;

    /// <summary>Where the mouse went down and on what, and the project whose name is there; null when that is no project's.</summary>
    private (uint Pointer, Point At, string Id, DependencyObject? On)? press;
    /// <summary>The names while one is dragged, over the list, which stays as it is under them to come back to.</summary>
    private DraggedProjects? dragged;
    private UIElement? listens;
    /// <summary>One object: a handler is taken off by the one it was put on with.</summary>
    private KeyEventHandler? giveUp;
    private DispatcherQueueTimer? scrolls;

    private void TakeDrags()
    {
        // The buttons take what they are pressed with: this hears of it all the same.
        room.AddHandler(PointerPressedEvent, new PointerEventHandler(Pressed), handledEventsToo: true);
        room.AddHandler(PointerMovedEvent, new PointerEventHandler(Moved), handledEventsToo: true);
        room.AddHandler(PointerReleasedEvent, new PointerEventHandler(Released), handledEventsToo: true);
        room.PointerCaptureLost += (_, e) =>
        {
            // Not the button's, from which the drag took it.
            if (!ReferenceEquals(e.OriginalSource, room)) return;
            press = null;
            Mover.Drop();
        };
        KeyDown += Undoes;
        Watch(Mover, DrawDrag, nameof(ProjectMover.Drag));
        Mover.Changed += Heard;
        Unloaded += (_, _) => { if (!IsLoaded) { Mover.Changed -= Heard; Mover.Drop(); } };
        Loaded += (_, _) => { Mover.Changed -= Heard; Mover.Changed += Heard; };

        void Heard(string what)
        {
            if (what == nameof(ProjectMover.Last) && Mover.Last is { } last) DispatcherQueue.TryEnqueue(() => Bring(last));
        }
    }

    private void Pressed(object sender, PointerRoutedEventArgs e)
    {
        press = null;
        var at = e.GetCurrentPoint(room);
        // A finger on the list scrolls it.
        if (e.Pointer.PointerDeviceType == PointerDeviceType.Touch || !at.Properties.IsLeftButtonPressed) return;
        foreach (var id in Store.Sidebar.ProjectIds)
        {
            if (HeadOf(id) is { } head && Within(head).Contains(at.Position)) press = (e.Pointer.PointerId, at.Position, id, e.OriginalSource as DependencyObject);
        }
    }

    private FrameworkElement? HeadOf(string id) => list.Of("project " + id) as FrameworkElement;

    private Rect Within(FrameworkElement head) => head.TransformToVisual(room).TransformBounds(new(0, 0, head.ActualWidth, head.ActualHeight));

    private void Moved(object sender, PointerRoutedEventArgs e)
    {
        if (press is not { } began || began.Pointer != e.Pointer.PointerId) return;
        var at = e.GetCurrentPoint(room).Position;
        if (Mover.Drag is { } drag)
        {
            drag.MoveTo(at.X, at.Y);
            Scrolls(drag);
            return;
        }
        if (Math.Max(Math.Abs(at.X - began.At.X), Math.Abs(at.Y - began.At.Y)) < ProjectDrag.Threshold) return;
        // Taken from the button, which has to let it go first and then is not clicked, wherever the mouse is let go. From what was pressed:
        // a quick mouse is over another row by now.
        for (var held = began.On; held is not null && held != room; held = VisualTreeHelper.GetParent(held)) (held as UIElement)?.ReleasePointerCapture(e.Pointer);
        if (HeadOf(began.Id) is not { } head || !room.CapturePointer(e.Pointer) || !Mover.Begin(began.Id, Within(head).Y, (at.X, at.Y), room.ActualHeight)) press = null;
        else Scrolls(Mover.Drag!);
    }

    private void Released(object sender, PointerRoutedEventArgs e)
    {
        if (press?.Pointer != e.Pointer.PointerId) return;
        press = null;
        Mover.LetGo();
        room.ReleasePointerCapture(e.Pointer);
    }

    /// <summary>At the edge of its room the list moves on by itself while the pointer rests there.</summary>
    private void Scrolls(ProjectDrag drag)
    {
        if (scrolls is { IsRunning: true } || !drag.Scroll()) return;
        scrolls ??= Timer();
        scrolls.Start();

        DispatcherQueueTimer Timer()
        {
            var timer = DispatcherQueue.CreateTimer();
            timer.Interval = TimeSpan.FromMilliseconds(16);
            timer.Tick += (_, _) => { if (Mover.Drag?.Scroll() != true) timer.Stop(); };
            return timer;
        }
    }

    private void DrawDrag()
    {
        if (dragged is not null) room.Children.Remove(dragged);
        dragged = null;
        listens?.RemoveHandler(PreviewKeyDownEvent, giveUp);
        listens = null;
        scroll.Opacity = Mover.Drag is null ? 1 : 0;
        if (Mover.Drag is not { } drag) return;
        room.Children.Add(dragged = new(drag, Store));
        // Before anything else hears of it: Esc closes what is open in the window.
        listens = XamlRoot.Content;
        listens.AddHandler(PreviewKeyDownEvent, giveUp ??= new(GivesUp), handledEventsToo: true);
    }

    private void GivesUp(object sender, KeyRoutedEventArgs e)
    {
        if (e.Key != VirtualKey.Escape) return;
        e.Handled = true;
        press = null;
        Mover.Drop();
        room.ReleasePointerCaptures();
    }

    /// <summary>What the person moved is in view, and a screen reader says where it is.</summary>
    private void Bring(ProjectMover.Move move)
    {
        Draw();
        UpdateLayout();
        if (HeadOf(move.Id) is not { } head) return;
        head.StartBringIntoView(new() { AnimationDesired = false });
        FrameworkElementAutomationPeer.CreatePeerForElement(this)?.RaiseNotificationEvent(AutomationNotificationKind.ActionCompleted, AutomationNotificationProcessing.MostRecent, move.Said, "project-moved");
    }

    /// <summary><paramref name="name"/> with the keys that move project <paramref name="id"/>.</summary>
    private ProjectName Moves(string id, ProjectName name)
    {
        var how = L.Text("拖动可以调整顺序，也可以按 Alt+↑ 或 Alt+↓");
        AutomationProperties.SetHelpText(name.Opens, how);
        ToolTipService.SetToolTip(name.Opens, $"{Store.Project(id)?.Name}\n{how}");
        name.Opens.KeyDown += (_, e) =>
        {
            if (e.Key is not (VirtualKey.Up or VirtualKey.Down) || !Composer.Held(VirtualKey.Menu) || Composer.Held(VirtualKey.Control) || Composer.Held(VirtualKey.Shift)) return;
            e.Handled = true;
            Mover.By(id, e.Key == VirtualKey.Up ? -1 : 1);
        };
        return name;
    }

    /// <summary>Ctrl+Z and Ctrl+Y while the sidebar has the keyboard; a field in it has its own.</summary>
    private void Undoes(object sender, KeyRoutedEventArgs e)
    {
        if (e.Handled || e.OriginalSource is TextBox || !Composer.Held(VirtualKey.Control) || Composer.Held(VirtualKey.Menu)) return;
        var again = e.Key == VirtualKey.Y || e.Key == VirtualKey.Z && Composer.Held(VirtualKey.Shift);
        if (again ? !Mover.MayRedo : e.Key != VirtualKey.Z || !Mover.MayUndo) return;
        e.Handled = true;
        if (again) Mover.Redo();
        else Mover.Undo();
    }
}

/// <summary>The list of projects as one is dragged through it: the names, a line where it lands, and its name at the pointer.</summary>
internal sealed partial class DraggedProjects : View
{
    private readonly ProjectDrag drag;
    private readonly AppStore store;
    private readonly StackPanel names = new() { VerticalAlignment = VerticalAlignment.Top };
    private readonly Border line = new() { Height = 2, CornerRadius = new(1), Background = Theme.Accent, Margin = new(8, 0, 8, 0), VerticalAlignment = VerticalAlignment.Top };
    private readonly Border held;
    private readonly TextBlock name = Parts.Text("", Face.Section);

    public DraggedProjects(ProjectDrag drag, AppStore store)
    {
        (this.drag, this.store) = (drag, store);
        IsHitTestVisible = false;
        held = new()
        {
            Child = name, Padding = new(10, 5, 10, 5), Background = Theme.Up, BorderBrush = Theme.Line2, BorderThickness = new(1), CornerRadius = Radius.Control,
            HorizontalAlignment = HorizontalAlignment.Left, VerticalAlignment = VerticalAlignment.Top, Shadow = new ThemeShadow(), Translation = new(0, 0, 16),
        };
        // On a canvas: a grid cuts what is higher than it before that is moved up, and the names at the foot would be missing.
        var all = new Grid { Children = { new Canvas { Children = { names } }, line, held } };
        AutomationProperties.SetAccessibilityView(all, AccessibilityView.Raw);
        Content = all;
        SizeChanged += (_, e) =>
        {
            all.Clip = new() { Rect = new(new(), e.NewSize) };
            Put();
        };
        held.SizeChanged += (_, _) => Put();
        Watch(store, Draw, nameof(AppStore.Sidebar));
        // At once, and not after the window's other work: it goes with the pointer.
        drag.Changed += Follow;
        Unloaded += (_, _) => { if (!IsLoaded) drag.Changed -= Follow; };
    }

    private void Follow(string what) => Put();

    private void Draw()
    {
        names.Children.Clear();
        foreach (var p in store.Sidebar.Projects)
        {
            var row = Parts.Line(0, Parts.Text(p.Name, Face.Section), Parts.Symbol(Icon.ChevronRight, 10, Theme.Faint));
            (row.Height, row.Margin, row.Padding, row.Spacing, row.Opacity) = (ProjectDrag.Name, new(0, ProjectDrag.Gap, 0, 0), new(9, 0, 8, 0), 9, p.Id == drag.Id ? 0.32 : 1);
            names.Children.Add(row);
            if (p.Id == drag.Id) name.Text = p.Name;
        }
        Put();
    }

    private void Put()
    {
        names.Width = ActualWidth;
        foreach (var row in names.Children.OfType<StackPanel>())
        {
            // The arrow keeps its room beside a name that is too long.
            if (row.Children[0] is TextBlock text) text.MaxWidth = Math.Max(0, ActualWidth - 40);
        }
        names.RenderTransform = new TranslateTransform { Y = drag.Top };
        line.RenderTransform = new TranslateTransform { Y = drag.Line - 1 };
        held.MaxWidth = Math.Max(0, ActualWidth);
        // At the pointer, and all of it in the list's room, over the line at its foot.
        held.RenderTransform = new TranslateTransform
        {
            X = Math.Max(0, Math.Min(drag.At.X + 14, ActualWidth - held.ActualWidth)), Y = Math.Max(0, Math.Min(drag.At.Y + 8, ActualHeight - held.ActualHeight - ProjectDrag.Gap)),
        };
    }
}
