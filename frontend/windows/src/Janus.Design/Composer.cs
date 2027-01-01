using Janus.Base;
using Janus.Platform;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Automation.Peers;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Documents;
using Microsoft.UI.Xaml.Input;
using Windows.ApplicationModel.DataTransfer;
using Windows.System;

namespace Janus.Design;

/// <summary>A field that grows with what is written in it, over a bar of what goes with it (<paramref name="foot"/>): its settings, the button that sends. Pictures are
/// pasted into it, dropped on it or picked, and stand over the words until they are sent.</summary>
public sealed partial class Composer : UserControl
{
    private readonly ISystemEffects effects;
    private readonly Action<Many<Attachment>> pictured;
    private readonly TextBox input;
    private readonly Written written;
    private readonly Border box;
    private readonly KeyedPanel pictures = new() { Orientation = Orientation.Horizontal, Spacing = 8, Visibility = Visibility.Collapsed };
    private readonly Button clip;
    private readonly TextBlock rest;

    /// <param name="typed">The person wrote: the draft now.</param>
    /// <param name="pictured">The person added a picture or took one out: those there are now.</param>
    /// <param name="send">The key that sends it was pressed.</param>
    /// <param name="key">Which key that is, asked each time: the settings change it.</param>
    /// <param name="keys">What is open over it takes a key first: whether it did.</param>
    /// <param name="answer">Ctrl+Enter (false) or Ctrl+Backspace (true) was pressed with nothing written; whether it answered something.</param>
    /// <param name="stood">Where the caret is now, told before the draft it is in.</param>
    public Composer(UIElement foot, double height, ISystemEffects effects, Action<string> typed, Action<Many<Attachment>> pictured, Action send, Func<SendKey> key, Func<VirtualKey, bool>? keys = null, Func<bool, bool>? answer = null, Action<Caret>? stood = null)
    {
        (this.effects, this.pictured) = (effects, pictured);
        IsTabStop = false;
        input = new()
        {
            AcceptsReturn = true, IsSpellCheckEnabled = false, TextWrapping = TextWrapping.Wrap, MinHeight = height, MaxHeight = 240, FontSize = Face.Text.Size, FontFamily = Face.Sans,
            PlaceholderForeground = Theme.Faint, BorderThickness = new(0), Padding = new(4, 2, 4, 2),
        };
        // The box round it is what is seen: the control's own ground and line go.
        foreach (var part in new[] { "Background", "BackgroundPointerOver", "BackgroundFocused", "BackgroundDisabled", "BorderBrush", "BorderBrushPointerOver", "BorderBrushFocused", "BorderBrushDisabled" })
            input.Resources["TextControl" + part] = Theme.Clear;
        Theme.Written(input.Resources);
        input.Resources["TextControlPlaceholderForegroundPointerOver"] = input.Resources["TextControlPlaceholderForegroundFocused"] = Theme.Faint;
        ScrollViewer.SetVerticalScrollBarVisibility(input, ScrollBarVisibility.Auto);
        rest = Parts.Text("", color: Theme.Faint);
        (rest.Padding, rest.VerticalAlignment, rest.IsHitTestVisible) = (input.Padding, VerticalAlignment.Top, false);
        AutomationProperties.SetAccessibilityView(rest, AccessibilityView.Raw);
        clip = Parts.Symbol(Icon.Attach, L.Text("添加图片"), Pick);
        ToolTipService.SetToolTip(clip, L.Text("添加图片（也可以直接粘贴截图，或把图片拖进来）"));
        box = new()
        {
            Child = Parts.Column(8, pictures, new Grid { Children = { input, rest } }, Parts.Row(6, 1, clip, foot)), Background = Theme.Up, BorderBrush = Theme.Line2, BorderThickness = new(1), CornerRadius = Radius.Box,
            Padding = new(12, 10, 12, 10), AllowDrop = true,
        };
        Content = box;
        written = new(input, typed, stood);
        input.GotFocus += (_, _) => box.BorderBrush = Theme.LineOn;
        input.LostFocus += (_, _) => box.BorderBrush = Theme.Line2;
        if (answer is not null) written.Answers(answer);
        written.Sends(key, send, pressed => keys?.Invoke(pressed) == true || pressed == VirtualKey.V && Held(VirtualKey.Control) && Paste());
        input.Paste += (_, e) => e.Handled = Paste();
        // The field answers for words by itself, and says it did.
        box.AddHandler(DragOverEvent, new DragEventHandler((_, e) => { if (Takes && Brought.Has(e.DataView, ImageFile.Kinds)) e.AcceptedOperation = DataPackageOperation.Copy; }), handledEventsToo: true);
        box.AddHandler(DropEvent, new DragEventHandler(async (_, e) => { if (Takes && Brought.Has(e.DataView, ImageFile.Kinds) && await Brought.Dropped(e, effects, async data => await ImageFile.Of(data)) is { } images) Add(images); }), handledEventsToo: true);
    }

    /// <summary>The pictures that go with the words, as the app has them.</summary>
    public Many<Attachment> Images
    {
        get;
        set
        {
            if (field.Equals(value)) return;
            field = value;
            pictures.Show(value.Select((picture, at) => new Keyed($"{picture.Name} {at}", picture, () => Picture(picture))));
            pictures.Visibility = value.Count > 0 ? Visibility.Visible : Visibility.Collapsed;
            Lay();
        }
    } = [];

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
        set
        {
            wanted |= !value && input.FocusState != FocusState.Unfocused;
            input.IsEnabled = value;
            Lay();
            // Not from another field the person has gone to meanwhile.
            if (value && wanted && XamlRoot is { } at && FocusManager.GetFocusedElement(at) is not (TextBox or PasswordBox)) TakeFocus();
        }
    }

    /// <summary>The draft as the app has it: shown unless the person is in the middle of a word.</summary>
    /// <param name="at">Where the caret goes when that is new to the field; null after all of it.</param>
    public void Show(string text, int? at = null) => written.Show(text, at);

    /// <summary>After what is written, faint: <paramref name="more"/>, which it still takes. Only where that is one line.</summary>
    public void Goes(string text, string? more)
    {
        rest.Inlines.Clear();
        if (string.IsNullOrEmpty(more) || text.Contains('\n', StringComparison.Ordinal)) return;
        rest.Inlines.Add(new Run { Text = text, Foreground = Theme.Clear });
        rest.Inlines.Add(new Run { Text = more });
    }

    public static bool Held(VirtualKey key) => Written.Held(key);

    /// <summary>The keyboard is meant for it. One that takes nothing yet, as while its agent starts, has it once it does.</summary>
    public void TakeFocus() => wanted = !input.Focus(FocusState.Programmatic);

    private bool wanted;

    private void Lay() => clip.IsEnabled = Takes && Images.Count < Attachment.Most;

    // MARK: Pictures

    private Grid Picture(Attachment picture)
    {
        var remove = Parts.Symbol(Icon.Close, L.Text($"移除 {picture.Name}"), () => Have([.. Images.Where(i => i != picture)]), size: 9);
        ToolTipService.SetToolTip(remove, L.Text("移除这张图片"));
        (remove.Width, remove.Height, remove.Background, remove.HorizontalAlignment, remove.VerticalAlignment) = (18, 18, Theme.Up, HorizontalAlignment.Right, VerticalAlignment.Top);
        remove.Resources["ButtonBackground"] = Theme.Up;
        return new() { Children = { ImageFile.Thumb(() => Task.FromResult<byte[]?>(picture.Data), L.Text($"图片 {picture.Name}"), 56), remove } };
    }

    private void Have(Many<Attachment> now)
    {
        Images = now;
        pictured(now);
    }

    private void Add(IReadOnlyList<Attachment> more)
    {
        if (more.Count > 0) Have([.. Images.Concat(more).Take(Attachment.Most)]);
    }

    private async void Pick()
    {
        Add(await ImageFile.Read(await effects.PickFiles(ImageFile.Types)));
        TakeFocus();
    }

    /// <summary>Paste what the clipboard brings, when that may be a picture; false leaves it to the field, which pastes words.</summary>
    private bool Paste()
    {
        if (!Takes) return false;
        try { if (!ImageFile.Kinds.Any(Clipboard.GetContent().Contains)) return false; }
        catch (Exception) { /* Another program holds it: what it brings is seen once it lets go. */ }
        Take();
        return true;
    }

    private async void Take()
    {
        // Asked for anew each time: what was handed out while another program had the clipboard stays unreadable.
        var brought = await effects.Bring<object>(async () =>
        {
            var data = Clipboard.GetContent();
            return await ImageFile.Of(data) is { Count: > 0 } images ? images : await ImageFile.Words(data);
        });
        if (brought is IReadOnlyList<Attachment> pictures) Add(pictures);
        else if (brought is string words) input.SelectedText = words;
    }
}
