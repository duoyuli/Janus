using Microsoft.UI.Xaml.Input;
using Windows.System;

namespace Janus.Design;

/// <summary>Keys as the menus and the list of keys write them, `Ctrl+Shift+M`, and what Windows calls them.</summary>
public static class Pressing
{
    /// <summary>The key and those held with it.</summary>
    private static (VirtualKey Key, VirtualKeyModifiers With) Of(string keys)
    {
        var parts = keys.Split('+');
        var with = parts[..^1].Aggregate(VirtualKeyModifiers.None, (all, part) => all | part switch
        {
            "Ctrl" => VirtualKeyModifiers.Control,
            "Shift" => VirtualKeyModifiers.Shift,
            "Alt" => VirtualKeyModifiers.Menu,
            _ => throw new ArgumentException($"no key {part}", nameof(keys)),
        });
        return (parts[^1] switch
        {
            // The comma key, which has no name of its own.
            "," => (VirtualKey)188,
            "←" => VirtualKey.Left,
            "→" => VirtualKey.Right,
            "↑" => VirtualKey.Up,
            "↓" => VirtualKey.Down,
            [>= '0' and <= '9' or >= 'A' and <= 'Z'] one => (VirtualKey)one[0],
            var name => Enum.Parse<VirtualKey>(name),
        }, with);
    }

    public static KeyboardAccelerator Accelerator(string keys)
    {
        var (key, with) = Of(keys);
        return new() { Key = key, Modifiers = with };
    }

    /// <summary>Whether <paramref name="pressed"/>, with what is held now, is <paramref name="keys"/>.</summary>
    public static bool Is(VirtualKey pressed, string keys)
    {
        var (key, with) = Of(keys);
        return pressed == key && Composer.Held(VirtualKey.Control) == with.HasFlag(VirtualKeyModifiers.Control) && Composer.Held(VirtualKey.Shift) == with.HasFlag(VirtualKeyModifiers.Shift)
            && Composer.Held(VirtualKey.Menu) == with.HasFlag(VirtualKeyModifiers.Menu);
    }
}
