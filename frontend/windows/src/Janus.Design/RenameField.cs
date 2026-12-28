using Janus.Base;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Input;
using Windows.System;

namespace Janus.Design;

/// <summary>A title edited in place, for as long as the cursor is in it: Enter keeps what was typed, Esc puts the title back. Going anywhere else ends it too, and asks first
/// whether to keep a title that was changed. Keeping the title as it was sends nothing.</summary>
public sealed partial class RenameField : UserControl
{
    private readonly string title;
    private readonly Func<string, Task<bool>> ask;
    private readonly Action<string> commit;
    private readonly Action cancel;
    private readonly TextField box;
    private string typed;
    private readonly PointerEventHandler pressed;
    private UIElement? page;
    private bool done;

    /// <param name="ask">Whether to keep a changed title the person left without Enter.</param>
    public RenameField(string title, Func<string, Task<bool>> ask, Action<string> commit, Action cancel)
    {
        (this.title, this.ask, this.commit, this.cancel) = (title, ask, commit, cancel);
        typed = title;
        box = new(L.Text("新标题"), title, text => typed = text, L.Text("标题"));
        box.KeyDown += (_, e) =>
        {
            // Enter that ends a composed word reaches the input method, not this.
            if (e.Key is not (VirtualKey.Escape or VirtualKey.Enter)) return;
            e.Handled = true;
            Finish(keep: e.Key == VirtualKey.Enter);
        };
        box.LostFocus += (_, _) => Leave();
        IsTabStop = false;
        Content = box;
        pressed = (_, e) => { if (!Inside(e.OriginalSource as DependencyObject)) Leave(); };
        Loaded += (_, _) =>
        {
            box.TakeFocus();
            // Most of what is pressed takes no cursor, so the field would not know.
            page = XamlRoot.Content;
            page.AddHandler(PointerPressedEvent, pressed, handledEventsToo: true);
        };
        Unloaded += (_, _) => page?.RemoveHandler(PointerPressedEvent, pressed);
    }

    private bool Inside(DependencyObject? at)
    {
        for (; at is not null; at = Microsoft.UI.Xaml.Media.VisualTreeHelper.GetParent(at))
            if (ReferenceEquals(at, this)) return true;
        return false;
    }

    private string Typed => typed.Trim();

    /// <summary>The person went elsewhere without saying what becomes of it. A menu of the field's own (paste, spelling) is no elsewhere.</summary>
    private async void Leave()
    {
        if (done || box.MenuOpen) return;
        // Asking takes the cursor, which comes back here.
        done = true;
        if (Typed.Length > 0 && Typed != title && await ask(Typed)) commit(Typed);
        else cancel();
    }

    private void Finish(bool keep)
    {
        if (done) return;
        done = true;
        if (keep && Typed != title) commit(Typed);
        else cancel();
    }
}
