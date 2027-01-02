using Janus.Base;
using Janus.Design;
using Janus.State;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Input;
using Microsoft.UI.Xaml.Media;

namespace Janus.Driver;

/// <summary>What is written and picked in the settings' forms, and the keyboard in them.</summary>
public sealed partial class Snapshots
{
    private const ushort Shift = 0x10, Control = 0x11, Alt = 0x12;

    /// <summary>`key &lt;name&gt; [times]`, given to whatever has the focus: down, up, tab, shift-tab, space, enter, escape, comma, a letter or a digit, with `ctrl-`, `shift-` and `alt-` before it.</summary>
    private async Task Keys(string arg)
    {
        var (name, times) = Cut(arg, ' ');
        var parts = name.Split('-');
        ushort[] with = [.. parts[..^1].Select(p => p switch { "ctrl" => Control, "shift" => Shift, "alt" => Alt, _ => throw new InvalidOperationException($"no key {name}") })];
        ushort key = parts[^1] switch
        {
            "down" => 0x28,
            "up" => 0x26,
            "left" => 0x25,
            "right" => 0x27,
            "tab" => 0x09,
            "space" => 0x20,
            "enter" => 0x0D,
            "escape" => 0x1B,
            "end" => 0x23,
            "comma" => 0xBC,
            [>= '0' and <= '9' or >= 'a' and <= 'z'] one => char.ToUpperInvariant(one[0]),
            _ => throw new InvalidOperationException($"no key {name}"),
        };
        for (var i = 0; i < (int.TryParse(times, out var n) ? n : 1); i++)
        {
            await Hand.Press(window, key, with);
            await Task.Delay(120);
        }
    }

    /// <summary>`letters &lt;text&gt;`: typed into the field that has the focus, and seen there. `letters-anywhere` types where there may be none.</summary>
    private async Task Letters(string text)
    {
        var into = FocusManager.GetFocusedElement(window.Page.XamlRoot);
        string? Holds() => into switch { TextBox field => field.Text, PasswordBox field => field.Password, _ => null };
        if (Holds() is not { } before) throw new Missed($"「{text}」 was not typed: no field has the focus, {Focused() ?? "nothing"} has");
        await Hand.Type(window, text);
        for (var waited = 0; Holds() is not { } now || now == before || !now.Contains(text, StringComparison.Ordinal); waited++)
        {
            if (waited == 20) throw new Missed($"「{text}」 was not typed in: 「{AutomationProperties.GetName((DependencyObject)into)}」 has 「{Holds()}」, the focus is on {Focused() ?? "nothing"}, in front is {Hand.InFront()}");
            await Task.Delay(100);
        }
        // What goes by it is looked for a moment later.
        await Task.Delay(300);
    }

    /// <summary>What the control with the focus is called.</summary>
    private string? Focused() => window.Page.XamlRoot is { } root && FocusManager.GetFocusedElement(root) is DependencyObject on ? on is Control control ? Buttons.Name(control) : AutomationProperties.GetName(on) : null;

    /// <summary>Whether the keyboard is in the box a message or a goal is written in.</summary>
    private bool Typing()
    {
        for (var at = FocusManager.GetFocusedElement(window.Page.XamlRoot) as DependencyObject; at is not null; at = VisualTreeHelper.GetParent(at))
            if (at is Composer) return true;
        return false;
    }

    /// <summary>What is written in each field on screen, by its name, and how tall it is.</summary>
    private Json Written() => Json.List(Buttons.Everything(window).OfType<TextBox>().Select(t => Json.Of(("name", AutomationProperties.GetName(t)), ("text", t.Text), ("height", t.ActualHeight))));

    /// <summary>The digital employee on screen to edit, in the page or the sheet of a new one: what is written and not saved yet, and what the server says of it.</summary>
    private static Json EmployeeEdit(AppStores stores)
    {
        var (root, store) = (stores.Root, stores.Employees);
        var edit = root.Sheet is EmployeeSheet sheet ? sheet.Edit : root is { ShowingSettings: true, SettingsTab: SettingsTab.Employees, SettingsPeople: AppStore.PeoplePane.Employees } && store.Shown is { } shown ? store.Edit(shown) : null;
        return edit is null ? Json.Null : Json.Of(("draft", edit.Draft), ("dirty", edit.Dirty), ("picture", edit.Picture is not null), ("judged", edit.Judged));
    }
}
