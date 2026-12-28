using Janus.Base;
using Janus.State;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Input;

namespace Janus.Driver;

/// <summary>What is written and picked in the settings' forms, and the keyboard in them.</summary>
public sealed partial class Snapshots
{
    private const ushort Shift = 0x10, Control = 0x11;

    /// <summary>`key &lt;name&gt; [times]`, given to whatever has the focus: down, up, tab, shift-tab, space, enter, escape, ctrl-s.</summary>
    private async Task Keys(string arg)
    {
        var (name, times) = Cut(arg, ' ');
        (ushort Key, ushort? With) key = name switch
        {
            "down" => (0x28, null),
            "up" => (0x26, null),
            "tab" => (0x09, null),
            "shift-tab" => (0x09, Shift),
            "space" => (0x20, null),
            "enter" => (0x0D, null),
            "escape" => (0x1B, null),
            "ctrl-s" => (0x53, Control),
            _ => throw new InvalidOperationException($"no key {name}"),
        };
        for (var i = 0; i < (int.TryParse(times, out var n) ? n : 1); i++)
        {
            Hand.Press(window, key.Key, key.With);
            await Task.Delay(120);
        }
    }

    /// <summary>`letters &lt;text&gt;`: typed where the focus is.</summary>
    private async Task Letters(string text)
    {
        Hand.Type(window, text);
        await Task.Delay(300);
    }

    /// <summary>What the control with the focus is called.</summary>
    private string? Focused() => FocusManager.GetFocusedElement(window.Page.XamlRoot) is DependencyObject on ? AutomationProperties.GetName(on) : null;

    /// <summary>What is written in each field on screen, by its name.</summary>
    private Json Written() => Json.List(Buttons.Everything(window).OfType<TextBox>().Select(t => Json.Of(("name", AutomationProperties.GetName(t)), ("text", t.Text))));

    /// <summary>The digital employee on screen to edit, in the page or the sheet of a new one: what is written and not saved yet, and what the server says of it.</summary>
    private static Json EmployeeEdit(AppStores stores)
    {
        var (root, store) = (stores.Root, stores.Employees);
        var edit = root.Sheet is EmployeeSheet sheet ? sheet.Edit : root is { ShowingSettings: true, SettingsTab: SettingsTab.Employees, SettingsPeople: AppStore.PeoplePane.Employees } && store.Shown is { } shown ? store.Edit(shown) : null;
        return edit is null ? Json.Null : Json.Of(("draft", edit.Draft), ("dirty", edit.Dirty), ("picture", edit.Picture is not null), ("judged", edit.Judged));
    }
}
