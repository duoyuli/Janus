using Janus.Base;
using Microsoft.UI.Xaml;
using Windows.UI;

namespace Janus.Design;

/// <summary>The app's own appearance: the system's, or always light or dark.</summary>
public static class Appearance
{
    private const string Key = "janus.appearance";

    /// <summary>Each choice as it is kept, and in words.</summary>
    public static IReadOnlyList<(string Kept, string Title, ElementTheme Theme)> Choices =>
        [("system", L.Text("跟随系统"), ElementTheme.Default), ("light", L.Text("浅色"), ElementTheme.Light), ("dark", L.Text("深色"), ElementTheme.Dark)];

    public static string Saved(Defaults defaults) => defaults.String(Key) ?? "system";

    public static void Apply(FrameworkElement root, Defaults defaults) => root.RequestedTheme = Choices.FirstOrDefault(c => c.Kept == Saved(defaults)).Theme;

    /// <summary>Windows draws the title bar of <paramref name="window"/>, or the buttons in it: in Janus's colors, whenever those change. `PreferredTheme` would have it do so by itself, on a thread of its
    /// own, where it ends the app when Windows' colors change (microsoft/WindowsAppSDK#7084).</summary>
    public static void Frame(Window window)
    {
        void Dress()
        {
            var bar = window.AppWindow.TitleBar;
            Color ground = Theme.Ground.Color, ink = Theme.Ink.Color, faint = Theme.Faint.Color;
            (bar.BackgroundColor, bar.ForegroundColor, bar.InactiveBackgroundColor, bar.InactiveForegroundColor) = (ground, ink, ground, faint);
            (bar.ButtonBackgroundColor, bar.ButtonForegroundColor, bar.ButtonInactiveBackgroundColor, bar.ButtonInactiveForegroundColor) = (ground, ink, ground, faint);
            (bar.ButtonHoverBackgroundColor, bar.ButtonHoverForegroundColor) = (On(ground, Theme.Over.Color), ink);
            (bar.ButtonPressedBackgroundColor, bar.ButtonPressedForegroundColor) = (On(ground, Theme.Pressed.Color), ink);
        }
        Theme.Changed += Dress;
        window.Closed += (_, _) => Theme.Changed -= Dress;
        Dress();
    }

    /// <summary><paramref name="over"/> as it looks on <paramref name="ground"/>: Windows takes no color that is seen through.</summary>
    private static Color On(Color ground, Color over)
    {
        byte Part(byte below, byte above) => (byte)Math.Round(below + (above - below) * (over.A / 255.0));
        return Color.FromArgb(255, Part(ground.R, over.R), Part(ground.G, over.G), Part(ground.B, over.B));
    }

    public static void Choose(string kept, FrameworkElement root, Defaults defaults)
    {
        defaults.Set(Key, kept);
        Apply(root, defaults);
    }
}
