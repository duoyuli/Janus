using Janus.Base;
using Microsoft.UI.Xaml;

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

    public static void Choose(string kept, FrameworkElement root, Defaults defaults)
    {
        defaults.Set(Key, kept);
        Apply(root, defaults);
    }
}
