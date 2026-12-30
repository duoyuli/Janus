using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Windows.Foundation;

namespace Janus.Design;

/// <summary>Words one after another with buttons among them, in one line: where there is no room for all, those that <see cref="Yields"/> are cut short, the last first; where that is not enough, it
/// goes on in the next line.</summary>
public sealed partial class OneLine : Panel
{
    /// <summary>The least of a part that is cut short: less says nothing.</summary>
    private const double Least = 96;

    /// <summary>The parts that may be cut short.</summary>
    public HashSet<UIElement> Yields { get; } = [];

    protected override Size MeasureOverride(Size availableSize)
    {
        var room = availableSize.Width;
        foreach (var part in Children) part.Measure(new(double.PositiveInfinity, double.PositiveInfinity));
        var over = Children.Sum(c => c.DesiredSize.Width) - room;
        foreach (var part in Children.Reverse().Where(Yields.Contains))
        {
            if (over <= 0) break;
            var had = part.DesiredSize.Width;
            var to = Math.Max(Math.Min(Least, had), had - over);
            part.Measure(new(to, double.PositiveInfinity));
            over -= had - to;
        }
        // Not in one line: each as wide as the room, at the most.
        if (over > 0.5)
            foreach (var part in Children) part.Measure(new(room, double.PositiveInfinity));
        var rows = Rows(room).ToList();
        return rows.Count == 0 ? default : new(Math.Min(room, rows.Max(r => r.Width)), rows.Sum(r => r.Height));
    }

    protected override Size ArrangeOverride(Size finalSize)
    {
        var y = 0.0;
        foreach (var (parts, _, height) in Rows(finalSize.Width))
        {
            var x = 0.0;
            foreach (var part in parts)
            {
                part.Arrange(new(x, y, part.DesiredSize.Width, height));
                x += part.DesiredSize.Width;
            }
            y += height;
        }
        return finalSize;
    }

    private IEnumerable<(List<UIElement> Parts, double Width, double Height)> Rows(double room)
    {
        List<UIElement> row = [];
        double width = 0, height = 0;
        foreach (var part in Children)
        {
            var size = part.DesiredSize;
            if (row.Count > 0 && width + size.Width > room + 0.5)
            {
                yield return (row, width, height);
                (row, width, height) = ([], 0, 0);
            }
            row.Add(part);
            width += size.Width;
            height = Math.Max(height, size.Height);
        }
        if (row.Count > 0) yield return (row, width, height);
    }
}
