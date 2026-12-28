using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;

namespace Janus.Design;

/// <summary>One thing of a list: which it is, what it shows, and how that is made. Two with the same key and equal content are drawn the same, so the one
/// there stays.</summary>
public sealed record Keyed(string Key, object? Content, Func<UIElement> Make);

/// <summary>A column of things read again and again: one that says the same as before keeps its element (its place, its focus, what is open in it), and only
/// those that changed, came or moved are touched.</summary>
public sealed partial class KeyedPanel : StackPanel
{
    private List<Keyed> shown = [];

    public void Show(IEnumerable<Keyed> next)
    {
        List<Keyed> wanted = [.. next];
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
    }
}
