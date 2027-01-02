using System.Diagnostics;
using Janus.Base;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Input;
using Microsoft.UI.Xaml.Media;

namespace Janus.Design;

/// <summary>One thing of a list: which it is, what it shows, and how that is made. Two with the same key and equal content are drawn the same, so the one
/// there stays.</summary>
public sealed record Keyed(string Key, object? Content, Func<UIElement> Make);

/// <summary>A column of things read again and again: one that says the same as before keeps its element (its place, its focus, what is open in it), and only
/// those that changed, came or moved are touched. The row in use is not moved, and a control in
/// use whose element is made anew gives the focus to the one of its name there, or of its part where its name says how things stand (<see cref="Renamed"/>).</summary>
public sealed partial class KeyedPanel : StackPanel
{
    /// <summary>How many more rows of a long list are made at a time, and for how long in one frame: what a frame has left over.</summary>
    private const int More = 2;
    private static readonly TimeSpan Spare = TimeSpan.FromMilliseconds(6);

    private readonly Drawing drawing;
    private List<Keyed> shown = [];
    /// <summary>All there is to show, while only the first <see cref="made"/> of it are made.</summary>
    private List<Keyed>? whole;
    private int made;
    private bool filling;

    public KeyedPanel() => drawing = new(this);

    /// <summary>Of a list that may be long, how many rows are made before it is seen: about as many as are in view. The others follow frame by frame, until all are made.
    /// A list that makes only those in view (`ListView`) opens as fast, but makes them while it is scrolled.</summary>
    public int? First
    {
        get;
        init
        {
            field = value;
            Loaded += (_, _) => Fill();
            // The keyboard goes by what is there: End to the last row, Tab to the next.
            PreviewKeyDown += (_, _) => Finish();
        }
    }

    /// <summary>When the row in use goes, nothing takes the keyboard in its place, whatever was used in it: the next one may hold a button that approves something. Elsewhere only a field leaves it so.</summary>
    public bool Rests { get; init; }

    /// <summary>Mark <paramref name="control"/> as the <paramref name="part"/> of its row: its name changes with what it does (「展开」, 「折叠」), and it keeps the focus all the same.</summary>
    public static T Renamed<T>(T control, string part) where T : Control
    {
        AutomationProperties.SetAutomationId(control, part);
        return control;
    }

    /// <summary>What finds a control again in the row made anew.</summary>
    private static (string Part, string Name) Goes(DependencyObject control) => AutomationProperties.GetAutomationId(control) is { Length: > 0 } part ? (part, "") : ("", AutomationProperties.GetName(control));

    public void Show(IEnumerable<Keyed> next)
    {
        List<Keyed> wanted = [.. next];
        // What is made already stays so; a list once made whole is kept whole.
        var most = First is { } first && (whole is not null || shown.Count == 0) ? Math.Max(first, made) : int.MaxValue;
        (whole, made) = wanted.Count > most ? (wanted, most) : (null, wanted.Count);
        Put(whole is null ? wanted : wanted[..made]);
        Fill();
    }

    /// <summary>As many rows to a frame as it has time for. What waits for the window to have nothing else to do is run several times between two frames, and holds it up again.</summary>
    private void Fill()
    {
        if (filling || whole is null || !IsLoaded) return;
        filling = true;
        CompositionTarget.Rendering += Grow;
    }

    private void Grow(object? sender, object e)
    {
        var began = Stopwatch.GetTimestamp();
        while (IsLoaded && whole is { } all && Stopwatch.GetElapsedTime(began) < Spare)
        {
            made += More;
            drawing.Do(() =>
            {
                Show(all);
                // Placing them is part of what they take.
                UpdateLayout();
            });
        }
        if (IsLoaded && whole is not null) return;
        CompositionTarget.Rendering -= Grow;
        filling = false;
    }

    /// <summary>What is not made yet, now.</summary>
    private void Finish()
    {
        if (whole is not { } all) return;
        made = all.Count;
        Show(all);
        UpdateLayout();
    }

    private void Put(List<Keyed> wanted)
    {
        var used = Used();
        var had = new Dictionary<string, (Keyed Of, UIElement Element)>(shown.Count);
        for (var i = 0; i < shown.Count; i++) had[shown[i].Key] = (shown[i], Children[i]);
        List<UIElement> elements = [.. wanted.Select(k => had.Remove(k.Key, out var before) && Equals(before.Of.Content, k.Content) ? before.Element : k.Make())];
        var goes = used is { } leaving && !elements.Contains(leaving.In);
        // Before it goes: Windows gives the keyboard to whatever comes next, and the words being typed with it.
        if (goes && (Rests || used!.Value.Control is TextBox or PasswordBox)) Rest();
        Order.Put(Children, elements, used?.In);
        shown = wanted;
        if (goes && used is { Key: var key, Control: var control } && Goes(control) is var which && which != ("", "") && Of(key) is { } there && Named(there, which) is { } again && !again.Focus(FocusState.Programmatic))
        {
            // One inside another control is on screen only once that one is laid out.
            UpdateLayout();
            again.Focus(FocusState.Programmatic);
        }
    }

    /// <summary>The keyboard is with the part of the window this is in, which does nothing with it, until the person goes on somewhere.</summary>
    private void Rest()
    {
        for (var at = VisualTreeHelper.GetParent(this); at is not null; at = VisualTreeHelper.GetParent(at))
        {
            if (at is not UserControl around) continue;
            var stop = around.IsTabStop;
            void Left(object sender, RoutedEventArgs e)
            {
                // What had it before says so too, a moment later.
                if (!ReferenceEquals(e.OriginalSource, around)) return;
                around.LostFocus -= Left;
                around.IsTabStop = stop;
            }
            around.IsTabStop = true;
            around.LostFocus += Left;
            if (around.Focus(FocusState.Programmatic)) return;
            around.LostFocus -= Left;
            around.IsTabStop = stop;
        }
    }

    /// <summary>What shows the thing of <paramref name="key"/>; null when it is not in the list.</summary>
    public UIElement? Of(string key) => shown.FindIndex(k => k.Key == key) is var at && at >= 0 ? Children[at] : null;

    /// <summary>The control in this list that has the focus, the element it is in, and that one's key.</summary>
    private (string Key, UIElement In, DependencyObject Control)? Used()
    {
        if (XamlRoot is null || FocusManager.GetFocusedElement(XamlRoot) is not DependencyObject focused) return null;
        for (var at = focused; at is not null; at = VisualTreeHelper.GetParent(at))
            if (at is UIElement element && Children.IndexOf(element) is var i && i >= 0) return (shown[i].Key, element, focused);
        return null;
    }

    /// <summary>The control that goes by <paramref name="name"/> in <paramref name="element"/>, which is not on screen yet: only what it was made of is looked through.</summary>
    private static Control? Named(object? element, (string, string) name) => element switch
    {
        Control control when Goes(control) == name => control,
        Panel panel => panel.Children.Select(c => Named(c, name)).FirstOrDefault(c => c is not null),
        Border border => Named(border.Child, name),
        ContentControl content => Named(content.Content, name),
        UserControl content => Named(content.Content, name),
        _ => null,
    };
}
