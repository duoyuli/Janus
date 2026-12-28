using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Media;

namespace Janus.Design;

/// <summary>Looking through what is on screen.</summary>
public static class Tree
{
    /// <summary>The first of its kind in <paramref name="of"/> that <paramref name="which"/> holds for.</summary>
    public static T? Descendant<T>(this DependencyObject of, Func<T, bool> which) where T : DependencyObject
    {
        for (var i = 0; i < VisualTreeHelper.GetChildrenCount(of); i++)
        {
            var child = VisualTreeHelper.GetChild(of, i);
            if (child is T one && which(one)) return one;
            if (child.Descendant(which) is { } inside) return inside;
        }
        return null;
    }
}
