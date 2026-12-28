using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Windows.Foundation;

namespace Janus.Design;

/// <summary>Two things: the main one, and beside it one of a set width; under each other where there is no room for both.</summary>
public sealed partial class Columns : Panel
{
    /// <summary>How wide the second is.</summary>
    public double Side { get; init; } = 300;
    /// <summary>The least the first keeps beside it.</summary>
    public double LeastMain { get; init; } = 540;
    public double Between { get; init; } = 16;

    /// <summary>Both as wide as their words are large.</summary>
    private double SideNow => Side * Face.Grown;

    private bool Beside(double room) => room >= LeastMain * Face.Grown + Between + SideNow;

    protected override Size MeasureOverride(Size availableSize)
    {
        var room = availableSize.Width;
        var beside = Beside(room);
        Children[0].Measure(new(beside ? room - SideNow - Between : room, double.PositiveInfinity));
        Children[1].Measure(new(beside ? SideNow : room, double.PositiveInfinity));
        double main = Children[0].DesiredSize.Height, side = Children[1].DesiredSize.Height;
        return new(room, beside ? Math.Max(main, side) : main + Between + side);
    }

    protected override Size ArrangeOverride(Size finalSize)
    {
        var room = finalSize.Width;
        double main = Children[0].DesiredSize.Height, side = Children[1].DesiredSize.Height;
        if (Beside(room))
        {
            Children[0].Arrange(new(0, 0, room - SideNow - Between, main));
            Children[1].Arrange(new(room - SideNow, 0, SideNow, side));
        }
        else
        {
            Children[0].Arrange(new(0, 0, room, main));
            Children[1].Arrange(new(0, main + Between, room, side));
        }
        return finalSize;
    }
}
