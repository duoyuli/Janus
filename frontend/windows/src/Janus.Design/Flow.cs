using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Windows.Foundation;

namespace Janus.Design;

/// <summary>Things side by side that go on in the next line where there is no more room: a sentence with fields in it, facts under a box.</summary>
public sealed partial class Flow : Panel
{
    public double Across { get; init; } = 8;
    public double Down { get; init; } = 6;
    /// <summary>The parts that only stand between two others, a dot: one whose next goes on in the next line is not shown.</summary>
    public HashSet<UIElement> Between { get; } = [];

    protected override Size MeasureOverride(Size availableSize)
    {
        foreach (var part in Children) part.Measure(new(availableSize.Width, double.PositiveInfinity));
        var rows = Rows(availableSize.Width).ToList();
        return rows.Count == 0 ? default : new(rows.Max(r => r.Width), rows.Sum(r => r.Height) + Down * (rows.Count - 1));
    }

    protected override Size ArrangeOverride(Size finalSize)
    {
        var y = 0.0;
        // Those that no line has.
        foreach (var part in Between) part.Arrange(default);
        foreach (var (parts, _, height) in Rows(finalSize.Width))
        {
            var x = 0.0;
            foreach (var part in parts)
            {
                part.Arrange(new(x, y, part.DesiredSize.Width, height));
                x += part.DesiredSize.Width + Across;
            }
            y += height + Down;
        }
        return finalSize;
    }

    private IEnumerable<(List<UIElement> Parts, double Width, double Height)> Rows(double room)
    {
        List<UIElement> row = [];
        double width = 0, height = 0;
        for (var i = 0; i < Children.Count; i++)
        {
            var (part, size) = (Children[i], Children[i].DesiredSize);
            if (Between.Contains(part) && (row.Count == 0 || i + 1 == Children.Count || width + 2 * Across + size.Width + Children[i + 1].DesiredSize.Width > room)) continue;
            if (row.Count > 0 && width + Across + size.Width > room)
            {
                yield return (row, width, height);
                (row, width, height) = ([], 0, 0);
            }
            width += (row.Count > 0 ? Across : 0) + size.Width;
            height = Math.Max(height, size.Height);
            row.Add(part);
        }
        if (row.Count > 0) yield return (row, width, height);
    }
}
