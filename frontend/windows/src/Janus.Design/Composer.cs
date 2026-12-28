using Janus.Base;
using Microsoft.UI.Input;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Input;
using Windows.System;
using Windows.UI.Core;

namespace Janus.Design;

/// <summary>A field that grows with what is written in it, over a bar of what goes with it (<paramref name="foot"/>): its settings, the button that sends.</summary>
public sealed partial class Composer : UserControl
{
    private readonly TextBox input;
    private readonly Typing typing = new();
    private readonly Border box;

    /// <param name="typed">The person wrote: the draft now.</param>
    /// <param name="send">Enter was pressed to send it.</param>
    public Composer(UIElement foot, double height, Action<string> typed, Action send)
    {
        IsTabStop = false;
        input = new()
        {
            AcceptsReturn = true, TextWrapping = TextWrapping.Wrap, MinHeight = height, MaxHeight = 240, FontSize = Face.Text.Size, FontFamily = Face.Sans, Foreground = Theme.Ink,
            PlaceholderForeground = Theme.Faint, BorderThickness = new(0), Padding = new(4, 2, 4, 2),
        };
        // The box round it is what is seen: the control's own ground and line go.
        foreach (var part in new[] { "Background", "BackgroundPointerOver", "BackgroundFocused", "BackgroundDisabled", "BorderBrush", "BorderBrushPointerOver", "BorderBrushFocused", "BorderBrushDisabled" })
            input.Resources["TextControl" + part] = Theme.Clear;
        input.Resources["TextControlForegroundPointerOver"] = input.Resources["TextControlForegroundFocused"] = Theme.Ink;
        input.Resources["TextControlPlaceholderForegroundPointerOver"] = input.Resources["TextControlPlaceholderForegroundFocused"] = Theme.Faint;
        ScrollViewer.SetVerticalScrollBarVisibility(input, ScrollBarVisibility.Auto);
        box = new() { Child = Parts.Column(8, input, foot), Background = Theme.Up, BorderBrush = Theme.Line2, BorderThickness = new(1), CornerRadius = Radius.Box, Padding = new(12, 10, 12, 10) };
        Content = box;
        input.TextCompositionStarted += (_, _) => typing.Began();
        input.TextCompositionEnded += (_, _) =>
        {
            var before = typing.Draft;
            var now = typing.Ended(Shown);
            if (now != Shown) Put(now);
            if (now != before) typed(now);
        };
        input.TextChanged += (_, _) => { if (typing.Typed(Shown)) typed(typing.Draft); };
        input.GotFocus += (_, _) => box.BorderBrush = Theme.LineOn;
        input.LostFocus += (_, _) => box.BorderBrush = Theme.Line2;
        input.PreviewKeyDown += (_, e) =>
        {
            if (e.Key != VirtualKey.Enter || !typing.Sends(SendKey, Held(VirtualKey.Shift), Held(VirtualKey.Control))) return;
            e.Handled = true;
            send();
        };
    }

    public SendKey SendKey { get; set; }

    /// <summary>What it is for, in the empty field and for assistive technology.</summary>
    public string Hint
    {
        get => input.PlaceholderText;
        set
        {
            if (input.PlaceholderText != value) Parts.Named(input, input.PlaceholderText = value);
        }
    }

    public bool Takes
    {
        get => input.IsEnabled;
        set => input.IsEnabled = value;
    }

    /// <summary>The field's text with the line ends everything else uses.</summary>
    private string Shown => input.Text.Replace("\r\n", "\n", StringComparison.Ordinal).Replace('\r', '\n');

    /// <summary>The draft as the app has it: shown unless the person is in the middle of a word.</summary>
    public void Show(string text)
    {
        if (typing.Write(text)) Put(text);
    }

    public void TakeFocus() => input.Focus(FocusState.Programmatic);

    private void Put(string text)
    {
        input.Text = text;
        input.SelectionStart = input.Text.Length;
    }

    private static bool Held(VirtualKey key) => InputKeyboardSource.GetKeyStateForCurrentThread(key).HasFlag(CoreVirtualKeyStates.Down);
}
