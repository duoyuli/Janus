using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Windows.Foundation;

namespace Janus.Design;

/// <summary>Two things at the two ends of a line, as a title and what can be done; where there is no room for both, the second goes under the first, at its start.</summary>
public sealed partial class Ends : Panel
{
    private const double Between = 12, Down = 4;

    private bool beside;

    public Ends(UIElement first, UIElement second)
    {
        Children.Add(first);
        Children.Add(second);
    }

    protected override Size MeasureOverride(Size availableSize)
    {
        var (room, first, second) = (availableSize.Width, Children[0], Children[1]);
        // How wide the first is in one line.
        first.Measure(new(double.PositiveInfinity, double.PositiveInfinity));
        second.Measure(new(room, double.PositiveInfinity));
        var (one, other) = (first.DesiredSize, second.DesiredSize);
        beside = one.Width + Between + other.Width <= room;
        if (beside) return new(one.Width + Between + other.Width, Math.Max(one.Height, other.Height));
        first.Measure(new(room, double.PositiveInfinity));
        return new(Math.Max(first.DesiredSize.Width, other.Width), first.DesiredSize.Height + Down + other.Height);
    }

    protected override Size ArrangeOverride(Size finalSize)
    {
        var (one, other) = (Children[0].DesiredSize, Children[1].DesiredSize);
        Children[0].Arrange(new(0, 0, beside ? finalSize.Width - Between - other.Width : finalSize.Width, beside ? finalSize.Height : one.Height));
        Children[1].Arrange(beside ? new(finalSize.Width - other.Width, 0, other.Width, finalSize.Height) : new(0, one.Height + Down, Math.Min(other.Width, finalSize.Width), other.Height));
        return finalSize;
    }
}
