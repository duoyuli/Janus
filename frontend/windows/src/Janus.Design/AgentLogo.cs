using System.Globalization;
using Janus.Base;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Automation.Peers;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Markup;
using Microsoft.UI.Xaml.Media;
using Microsoft.UI.Xaml.Media.Imaging;
using Windows.UI;

namespace Janus.Design;

/// <summary>The mark of an Agent's kind (`codex`, `claude`…), wherever an Agent itself is shown, or of a service (`github`…). One of a single color takes the text's; a kind without a mark gets its
/// first letter.</summary>
public sealed partial class AgentLogo : UserControl
{
    public AgentLogo(string kind, double size = 18)
    {
        (Width, Height, IsTabStop) = (size, size, false);
        AutomationProperties.SetAccessibilityView(this, AccessibilityView.Raw);
        Content = Mark(kind, size);
    }

    private static UIElement Mark(string kind, double size)
    {
        var shapes = AgentMarks.Shapes(kind);
        if (shapes.Count > 0)
        {
            var canvas = new Canvas { Width = 24, Height = 24 };
            foreach (var shape in shapes)
                canvas.Children.Add(new Microsoft.UI.Xaml.Shapes.Path
                {
                    Data = (Geometry)XamlBindingHelper.ConvertValue(typeof(Geometry), shape.Data), Fill = shape.Color is { } color ? new SolidColorBrush(Read(color)) : Theme.Ink,
                });
            return new Viewbox { Child = canvas };
        }
        if (AgentMarks.Picture(kind) is { } png)
        {
            var picture = new BitmapImage { DecodePixelType = DecodePixelType.Logical, DecodePixelWidth = (int)Math.Ceiling(size) };
            using (png) picture.SetSource(png.AsRandomAccessStream());
            return new Image { Source = picture };
        }
        var letter = Parts.Text(kind.Length == 0 ? "" : kind[..1].ToUpperInvariant(), new(size * 0.8, Face.Strong.Weight));
        letter.HorizontalAlignment = HorizontalAlignment.Center;
        return letter;
    }

    private static Color Read(string hex)
    {
        var v = uint.Parse(hex.AsSpan(1), NumberStyles.HexNumber, CultureInfo.InvariantCulture);
        return Color.FromArgb(0xff, (byte)(v >> 16), (byte)(v >> 8), (byte)v);
    }
}
