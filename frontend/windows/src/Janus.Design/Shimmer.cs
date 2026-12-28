using System.Numerics;
using Microsoft.UI.Composition;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Hosting;
using Microsoft.UI.Xaml.Media;
using Windows.UI.ViewManagement;

namespace Janus.Design;

/// <summary>A light that passes over the words of what is still going on, instead of a spinner. The compositor moves it: no frame of it runs on the thread of the page.</summary>
public static class Shimmer
{
    private static readonly TimeSpan Period = TimeSpan.FromSeconds(1.6);
    private static readonly UISettings System = new();
    private static readonly AccessibilitySettings Contrast = new();

    /// <summary>Not where Windows shows no animations, nor in a high contrast theme.</summary>
    public static TextBlock Over(TextBlock text)
    {
        if (!System.AnimationsEnabled || Contrast.HighContrast) return text;
        text.Loaded += (_, _) => Light(text);
        text.ActualThemeChanged += (_, _) => Light(text);
        text.Unloaded += (_, _) => { if (!text.IsLoaded) ElementCompositionPreview.SetElementChildVisual(text, null); };
        return text;
    }

    private static void Light(TextBlock text)
    {
        var maker = ElementCompositionPreview.GetElementVisual(text).Compositor;
        var ink = ((SolidColorBrush)Theme.Ink).Color;
        var clear = ink with { A = 0 };
        var band = maker.CreateLinearGradientBrush();
        // Each edge starts off one end of the line and leaves it at the other.
        foreach (var (color, from) in new[] { (clear, -0.4f), (ink, -0.2f), (clear, 0f) })
        {
            var stop = maker.CreateColorGradientStop(from, color);
            band.ColorStops.Add(stop);
            var move = maker.CreateScalarKeyFrameAnimation();
            move.InsertKeyFrame(0, from);
            move.InsertKeyFrame(1, from + 1.4f, maker.CreateLinearEasingFunction());
            (move.Duration, move.IterationBehavior) = (Period, AnimationIterationBehavior.Forever);
            stop.StartAnimation(nameof(CompositionColorGradientStop.Offset), move);
        }
        // The letters themselves, as they are written over: the light is only where they are.
        var letters = maker.CreateMaskBrush();
        (letters.Source, letters.Mask) = (band, text.GetAlphaMask());
        var light = maker.CreateSpriteVisual();
        (light.Brush, light.RelativeSizeAdjustment) = (letters, Vector2.One);
        ElementCompositionPreview.SetElementChildVisual(text, light);
    }
}
