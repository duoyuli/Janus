using System.Globalization;
using Janus.Base;
using Janus.Design;
using Janus.Wire;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Automation.Peers;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Controls.Primitives;

namespace Janus.Review;

/// <summary>A form's questions, as the server read them from its schema.</summary>
public sealed partial class RequestCard
{
    private StackPanel Questions()
    {
        var all = Parts.Column(12);
        foreach (var field in card.Fields)
        {
            var title = Parts.Row(4, 1, Parts.Text(field.Title, new(Face.Note.Size, new(500)), wrap: true), field.Required ? Parts.Text("*", Face.Note, Theme.Faint) : null);
            var asked = Parts.Column(5, title);
            Add(asked, field.Description, Face.Note, Theme.Faint);
            asked.Children.Add(Answer(field));
            if (field.Custom is var (key, placeholder)) asked.Children.Add(Typed(key, field.Title, placeholder, null));
            all.Children.Add(asked);
        }
        return all;
    }

    private FrameworkElement Answer(AskField field)
    {
        switch (field.Kind)
        {
            case AskField.Kinds.Choice or AskField.Kinds.Multi:
                var choices = new Flow { Down = 8 };
                foreach (var choice in field.Choices) choices.Children.Add(Option(field, choice));
                return Parts.Named(choices, field.Title);
            case AskField.Kinds.Bool:
                var yes = Live(new CheckBox { MinWidth = 0, HorizontalAlignment = HorizontalAlignment.Left });
                Parts.Named(yes, field.Title);
                yes.Click += (_, _) => asks.Value(card, field.Key, yes.IsChecked == true);
                settle.Add(() => yes.IsChecked = asks.Value(card, field.Key).Truthy);
                return yes;
            case AskField.Kinds.Number:
                var number = Live(new TextField(field.Title, asks.Value(card, field.Key).Str, typed => asks.Number(card, field.Key, typed)));
                // It does not follow the draft: `3.` on the way to `3.5` counts as 3.
                (number.Width, number.HorizontalAlignment) = (200, HorizontalAlignment.Left);
                return number;
            default: return Typed(field.Key, field.Title, "", field.Kind == AskField.Kinds.Text ? 3 * Reading.LineHeight + 12 : null);
        }
    }

    private TextField Typed(string key, string label, string placeholder, double? lines)
    {
        var box = Live(new TextField(label, asks.Value(card, key).Str, text => asks.Value(card, key, text), placeholder, lines));
        settle.Add(() => box.Show(asks.Value(card, key).Str));
        return box;
    }

    /// <summary>One option, picked before the form goes: a mark says which, not the ground alone. Picked again, it is taken back.</summary>
    private ToggleButton Option(AskField field, AskField.Choice choice)
    {
        var multi = field.Kind == AskField.Kinds.Multi;
        var mark = Parts.Symbol(Icon.Check, 14, Theme.Faint);
        mark.VerticalAlignment = VerticalAlignment.Top;
        mark.Margin = new(0, 3, 0, 0);
        AutomationProperties.SetAccessibilityView(mark, AccessibilityView.Raw);
        var about = choice.About.Length == 0 ? null : Parts.Text(choice.About, Face.Note, Theme.Faint, wrap: true);
        var button = Live(new ToggleButton
        {
            Content = Parts.Row(8, 1, mark, Parts.Column(1, Parts.Text(choice.Label, wrap: true), about)), Padding = new(10, 6, 10, 6), CornerRadius = Radius.Control,
            HorizontalContentAlignment = HorizontalAlignment.Left,
        });
        foreach (var state in new[] { "", "PointerOver", "Pressed", "Disabled" })
        {
            button.Resources["ToggleButtonBackground" + state] = state is "" or "Disabled" ? Theme.Clear : Theme.Over;
            button.Resources["ToggleButtonBorderBrush" + state] = Theme.Line2;
            button.Resources["ToggleButtonBackgroundChecked" + state] = Theme.Up2;
            button.Resources["ToggleButtonBorderBrushChecked" + state] = Theme.Clear;
            button.Resources["ToggleButtonForegroundChecked" + state] = Theme.Ink;
        }
        Parts.Named(button, choice.Label);
        if (about is not null) AutomationProperties.SetHelpText(button, choice.About);
        button.Click += (_, _) => asks.Pick(card, field, choice);
        settle.Add(() =>
        {
            var on = asks.Picked(card, field, choice);
            button.IsChecked = on;
            // The symbol font's box and circle, empty and filled.
            mark.Glyph = ((char)(multi ? on ? 0xE73A : 0xE739 : on ? 0xECCB : 0xECCA)).ToString(CultureInfo.InvariantCulture);
            mark.Foreground = on ? Theme.Ink : Theme.Faint;
        });
        return button;
    }
}
