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
/// those that changed, came or moved are touched. A control in use whose element is made anew gives the focus to the one of its name there.</summary>
public sealed partial class KeyedPanel : StackPanel
{
    private List<Keyed> shown = [];

    public void Show(IEnumerable<Keyed> next)
    {
        List<Keyed> wanted = [.. next];
        var used = Used();
        var had = new Dictionary<string, (Keyed Of, UIElement Element)>(shown.Count);
        for (var i = 0; i < shown.Count; i++) had[shown[i].Key] = (shown[i], Children[i]);
        for (var i = 0; i < wanted.Count; i++)
        {
            var element = had.Remove(wanted[i].Key, out var before) && Equals(before.Of.Content, wanted[i].Content) ? before.Element : wanted[i].Make();
            if (i < Children.Count && ReferenceEquals(Children[i], element)) continue;
            Children.Remove(element);
            // One changed in place goes out first, so those after it stay where they are.
            if (before.Element is { } old && !ReferenceEquals(old, element) && Children.IndexOf(old) is var at && at >= 0) Children.RemoveAt(at);
            Children.Insert(Math.Min(i, Children.Count), element);
        }
        while (Children.Count > wanted.Count) Children.RemoveAt(Children.Count - 1);
        shown = wanted;
        if (used is { } control && wanted.FindIndex(k => k.Key == control.Key) is var on && on >= 0 && Children[on] is var there && !ReferenceEquals(there, control.In)) Named(there, control.Name)?.Focus(FocusState.Programmatic);
    }

    /// <summary>What shows the thing of <paramref name="key"/>; null when it is not in the list.</summary>
    public UIElement? Of(string key) => shown.FindIndex(k => k.Key == key) is var at && at >= 0 ? Children[at] : null;

    /// <summary>The control in this list that has the focus: the element it is in, that one's key, and its name.</summary>
    private (string Key, UIElement In, string Name)? Used()
    {
        if (XamlRoot is null || FocusManager.GetFocusedElement(XamlRoot) is not DependencyObject focused || AutomationProperties.GetName(focused) is not { Length: > 0 } name) return null;
        for (var at = focused; at is not null; at = VisualTreeHelper.GetParent(at))
            if (at is UIElement element && Children.IndexOf(element) is var i && i >= 0) return (shown[i].Key, element, name);
        return null;
    }

    /// <summary>The control called <paramref name="name"/> in <paramref name="element"/>, which is not on screen yet: only what it was made of is looked through.</summary>
    private static Control? Named(object? element, string name) => element switch
    {
        Control control when AutomationProperties.GetName(control) == name => control,
        Panel panel => panel.Children.Select(c => Named(c, name)).FirstOrDefault(c => c is not null),
        Border border => Named(border.Child, name),
        ContentControl content => Named(content.Content, name),
        UserControl content => Named(content.Content, name),
        _ => null,
    };
}
