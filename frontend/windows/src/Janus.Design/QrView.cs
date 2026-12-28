using System.Runtime.InteropServices.WindowsRuntime;
using Janus.Base;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Media;
using Microsoft.UI.Xaml.Media.Imaging;

namespace Janus.Design;

/// <summary>A code for a phone to scan, dark on white whatever the theme: a phone reads no other.</summary>
public static class QrView
{
    /// <summary>Pixels of a module: more than it is shown with, so none is lost on any screen.</summary>
    private const int Module = 8;
    /// <summary>The light modules a reader needs around it.</summary>
    private const int Margin = 4;

    /// <param name="label">What it is, for one who cannot see it.</param>
    public static Border Of(QrCode code, string label, double side)
    {
        var width = (code.Size + 2 * Margin) * Module;
        var pixels = new byte[width * width * 4];
        for (var y = 0; y < width; y++)
            for (var x = 0; x < width; x++)
            {
                var (column, row, at) = (x / Module - Margin, y / Module - Margin, (y * width + x) * 4);
                var dark = column >= 0 && row >= 0 && column < code.Size && row < code.Size && code[column, row];
                pixels[at] = pixels[at + 1] = pixels[at + 2] = dark ? (byte)0 : (byte)255;
                pixels[at + 3] = 255;
            }
        var picture = new WriteableBitmap(width, width);
        pixels.CopyTo(picture.PixelBuffer);
        picture.Invalidate();
        return new() { Child = Parts.Named(new Image { Source = picture, Width = side, Height = side, Stretch = Stretch.Uniform }, label), CornerRadius = Radius.Field };
    }
}
