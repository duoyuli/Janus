using Janus.Base;
using Microsoft.UI.Windowing;
using Microsoft.UI.Xaml;
using Windows.UI.ViewManagement;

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

    /// <summary>Windows draws the title bar of <paramref name="window"/>, or the buttons in it: in the look <paramref name="page"/> has now, and whenever it gets another. A high contrast theme has colors
    /// of its own for them.</summary>
    public static void Frame(Window window, FrameworkElement page)
    {
        void Dress() => window.AppWindow.TitleBar.PreferredTheme = Contrast.HighContrast ? TitleBarTheme.UseDefaultAppMode : page.ActualTheme == ElementTheme.Dark ? TitleBarTheme.Dark : TitleBarTheme.Light;
        page.ActualThemeChanged += (_, _) => Dress();
        page.Loaded += (_, _) => Dress();
        Dress();
    }

    private static readonly AccessibilitySettings Contrast = new();

    public static void Choose(string kept, FrameworkElement root, Defaults defaults)
    {
        defaults.Set(Key, kept);
        Apply(root, defaults);
    }
}
