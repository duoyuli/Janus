using Janus.Base;
using Microsoft.UI.Input;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Input;
using Microsoft.UI.Xaml.Media;
using Windows.System;
using Windows.UI.Core;

namespace Janus.Design;

/// <summary>What is written in <paramref name="input"/> as the app reads it (`Typing`): never half a word an input method composes, its line ends those of everything else.</summary>
internal sealed class Written
{
    private readonly TextBox input;
    private readonly Typing typing = new();
    private readonly Action<Caret>? stood;

    /// <param name="typed">The person wrote: the draft now.</param>
    /// <param name="stood">Where the caret is now, told before the draft it is in.</param>
    public Written(TextBox input, Action<string> typed, Action<Caret>? stood = null)
    {
        (this.input, this.stood) = (input, stood);
        input.TextCompositionStarted += (_, _) => typing.Began();
        input.TextCompositionEnded += (_, _) =>
        {
            var before = typing.Draft;
            var now = typing.Ended(Shown);
            if (now != Shown) Put(now);
            Stand();
            if (now != before) typed(now);
        };
        input.TextChanged += (_, _) =>
        {
            if (!typing.Typed(Shown)) return;
            Stand();
            typed(typing.Draft);
        };
        if (stood is not null) input.SelectionChanged += (_, _) => Stand();
        // The words are measured at the width they had before: with another one the box is as tall as they were there, until all in it is measured once more, now that it has the new one.
        if (input.TextWrapping != TextWrapping.NoWrap)
            input.SizeChanged += (_, e) => { if (e.NewSize.Width != e.PreviousSize.Width) input.DispatcherQueue.TryEnqueue(() => Anew(input)); };
    }

    private static void Anew(DependencyObject part)
    {
        (part as UIElement)?.InvalidateMeasure();
        for (var i = 0; i < VisualTreeHelper.GetChildrenCount(part); i++) Anew(VisualTreeHelper.GetChild(part, i));
    }

    private string Shown => input.Text.Replace("\r\n", "\n", StringComparison.Ordinal).Replace('\r', '\n');

    /// <summary>Not while the field shows something the draft is not yet.</summary>
    private void Stand()
    {
        if (stood is not null && !typing.Composing && Shown == typing.Draft) stood(new(typing.Draft, input.SelectionStart));
    }

    /// <param name="at">Where the caret goes; null after all of it.</param>
    public void Show(string text, int? at = null)
    {
        if (typing.Write(text)) Put(text, at);
    }

    /// <summary>Enter does <paramref name="send"/>, with the keys <paramref name="key"/> says; the others are a new line. A key goes to <paramref name="first"/> before, unless an input
    /// method composes with it: whether it took it.</summary>
    public void Sends(Func<SendKey> key, Action send, Func<VirtualKey, bool>? first = null) => input.PreviewKeyDown += (_, e) =>
    {
        if (!typing.Composing && first?.Invoke(e.Key) == true)
        {
            e.Handled = true;
            return;
        }
        if (e.Key != VirtualKey.Enter || !typing.Sends(key(), Held(VirtualKey.Shift), Held(VirtualKey.Control))) return;
        e.Handled = true;
        send();
    };

    /// <summary>Ctrl+Enter and Ctrl+Backspace do <paramref name="answer"/> (true for the second) while nothing is written, which says whether they did anything.</summary>
    public void Answers(Func<bool, bool> answer) => input.PreviewKeyDown += (_, e) =>
    {
        if (e.Key is not (VirtualKey.Enter or VirtualKey.Back) || !typing.Answers(input.Text, Held(VirtualKey.Control), e.KeyStatus.WasKeyDown)) return;
        e.Handled = answer(e.Key == VirtualKey.Back);
    };

    public static bool Held(VirtualKey key) => InputKeyboardSource.GetKeyStateForCurrentThread(key).HasFlag(CoreVirtualKeyStates.Down);

    private void Put(string text, int? at = null)
    {
        input.Text = text;
        input.SelectionStart = at ?? input.Text.Length;
    }
}

/// <summary>A field of a form: one line, or several (`Lines`), on its own ground with a line round it.</summary>
public sealed partial class TextField : UserControl
{
    /// <summary>Whether <paramref name="key"/> is held down now.</summary>
    public static bool Held(VirtualKey key) => Written.Held(key);

    /// <summary>Whether the keyboard is in a field.</summary>
    public static bool Typing(XamlRoot window) => FocusManager.GetFocusedElement(window) is TextBox or PasswordBox or RichEditBox;

    private readonly TextBox input;
    private readonly Written written;

    /// <param name="label">What assistive technology calls it.</param>
    /// <param name="typed">The person wrote: what the field says now.</param>
    /// <param name="hint">In it while it is empty.</param>
    /// <param name="lines">How tall a field of several lines starts; null for one line.</param>
    /// <param name="enter">What Enter does; a new line is then Shift+Enter.</param>
    public TextField(string label, string text, Action<string> typed, string hint = "", double? lines = null, bool mono = false, Action? enter = null)
    {
        IsTabStop = false;
        input = Field.Dress(new TextBox { PlaceholderText = hint, PlaceholderForeground = Theme.Faint, FontFamily = mono ? Face.Code : Face.Sans, IsSpellCheckEnabled = !mono }, label);
        if (lines is { } height)
        {
            (input.AcceptsReturn, input.TextWrapping, input.MinHeight, input.MaxHeight) = (true, TextWrapping.Wrap, height, Math.Max(height, 360));
            ScrollViewer.SetVerticalScrollBarVisibility(input, ScrollBarVisibility.Auto);
        }
        else if (mono)
        {
            // Its line is lower than the other font's, and what is left over goes under it.
            var line = new TextBlock { Text = "0", FontFamily = Face.Code, FontSize = input.FontSize };
            line.Measure(new(double.PositiveInfinity, double.PositiveInfinity));
            var above = Math.Max(input.Padding.Top, Math.Round((input.MinHeight - input.BorderThickness.Top - input.BorderThickness.Bottom - line.DesiredSize.Height) / 2));
            input.Padding = input.Padding with { Top = above };
        }
        written = new(input, typed);
        written.Show(text);
        if (enter is not null) written.Sends(() => SendKey.Enter, enter);
        Content = input;
    }

    /// <summary>What the app has for it: shown unless the person is in the middle of a word.</summary>
    public void Show(string text) => written.Show(text);

    /// <summary>What is in it cannot be saved: a red line round it.</summary>
    public bool Invalid
    {
        get;
        set
        {
            field = value;
            Field.Mark(input, value);
        }
    }

    public bool Takes
    {
        get => input.IsEnabled;
        set => input.IsEnabled = value;
    }

    public void TakeFocus() => input.Focus(FocusState.Programmatic);

    /// <summary>Its own menu (paste, spelling) is open, which took the cursor for a moment.</summary>
    internal bool MenuOpen => input.ContextFlyout is { IsOpen: true } || input.SelectionFlyout is { IsOpen: true };
}

/// <summary>A field for a key: dots in the place of what is typed, which only the person can uncover, while they hold its button.</summary>
public sealed partial class SecretField : UserControl
{
    private readonly PasswordBox input;

    public SecretField(string label, string text, Action<string> typed, string hint = "")
    {
        IsTabStop = false;
        input = Field.Dress(new PasswordBox { PlaceholderText = hint, FontFamily = Face.Sans, Password = text }, label);
        input.PasswordChanged += (_, _) => typed(input.Password);
        Content = input;
    }

    public bool Takes
    {
        get => input.IsEnabled;
        set => input.IsEnabled = value;
    }
}

/// <summary>How the fields of a form look.</summary>
internal static class Field
{
    public static T Dress<T>(T input, string label) where T : Control
    {
        (input.FontSize, input.CornerRadius, input.MinHeight, input.Padding, input.BorderThickness) = (Face.Text.Size, Radius.Field, 34, new(10, 6, 10, 6), new(1));
        var r = input.Resources;
        foreach (var state in new[] { "", "PointerOver", "Focused", "Disabled" })
        {
            r["TextControlBackground" + state] = state == "Disabled" ? Theme.Pane : Theme.Up;
            r["TextControlPlaceholderForeground" + state] = Theme.Faint;
        }
        Theme.Written(r);
        r["TextControlBorderThemeThicknessFocused"] = new Thickness(1);
        Mark(input, wrong: false);
        return Parts.Named(input, label);
    }

    public static void Mark(Control input, bool wrong)
    {
        Brush line = wrong ? Theme.Del : Theme.Line2;
        var r = input.Resources;
        (r["TextControlBorderBrush"], r["TextControlBorderBrushPointerOver"], r["TextControlBorderBrushDisabled"]) = (line, line, Theme.Line);
        r["TextControlBorderBrushFocused"] = wrong ? Theme.Del : Theme.LineOn;
        input.BorderBrush = line;
    }
}

/// <summary>On or off. `Show` puts it as the app has it, which is no answer of the person's.</summary>
public sealed partial class Switch : UserControl
{
    private readonly ToggleSwitch toggle = new() { OnContent = "", OffContent = "", MinWidth = 0, Margin = new(0, -4, 0, -4) };
    private bool showing;

    public Switch(string label, bool on, Action<bool> turned)
    {
        IsTabStop = false;
        Show(on);
        toggle.Toggled += (_, _) => { if (!showing) turned(toggle.IsOn); };
        Content = Parts.Named(toggle, label);
    }

    /// <summary>One whose turn is kept somewhere: it goes back when <paramref name="keep"/> says it was not.</summary>
    public Switch(string label, bool on, Func<bool, Task<bool>> keep) : this(label, on, _ => { })
    {
        var turning = new Turning(on);
        toggle.Toggled += async (_, _) =>
        {
            if (!showing && await turning.Turn(toggle.IsOn, keep) is { } saved) Show(saved);
        };
    }

    public bool Takes
    {
        get => toggle.IsEnabled;
        set => toggle.IsEnabled = value;
    }

    public void Show(bool on)
    {
        showing = true;
        toggle.IsOn = on;
        showing = false;
    }
}
