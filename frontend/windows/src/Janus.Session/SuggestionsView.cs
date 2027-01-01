using Janus.Base;
using Janus.Design;
using Janus.State;
using Janus.Wire;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Controls;
using Windows.System;

namespace Janus.Session;

/// <summary>Beside a composer while something is written: the agent's commands after `/`, files after `@`, or why the draft cannot be sent. The keys stay in the field
/// (<see cref="Took"/>); a click takes one too.</summary>
public sealed partial class SuggestionsView : View
{
    private readonly SuggestionList offered;
    private readonly StackPanel list = Parts.Column(0);
    private readonly ScrollViewer room;
    private readonly Border box;
    private Many<Suggestions.Row> shown = [];

    public SuggestionsView(SuggestionList offered)
    {
        this.offered = offered;
        room = new() { Content = list, MaxHeight = 260, Padding = new(6), HorizontalScrollBarVisibility = ScrollBarVisibility.Disabled };
        box = new() { Child = room, Background = Theme.Up, BorderBrush = Theme.Line2, BorderThickness = new(1), CornerRadius = Radius.Pane };
        Content = box;
        Watch(offered, Draw);
    }

    /// <summary>What is offered takes <paramref name="key"/> from the composer while it is open: whether it did. <paramref name="enter"/>: what Enter does where there turns out to be
    /// nothing to take.</summary>
    public static bool Took(SuggestionList offered, VirtualKey key, Action enter)
    {
        if (offered.Rows.Count == 0 || Composer.Held(VirtualKey.Shift) || Composer.Held(VirtualKey.Control)) return false;
        switch (key)
        {
            case VirtualKey.Up: offered.Move(-1); return true;
            case VirtualKey.Down: offered.Move(1); return true;
            case VirtualKey.Tab: offered.Accept(); return true;
            case VirtualKey.Enter: offered.Accept(enter); return true;
            case VirtualKey.Escape: offered.Close(); return true;
            default: return false;
        }
    }

    private void Draw()
    {
        var (blocked, rows) = (offered.Now?.Blocked, offered.Rows);
        Visibility = rows.Count > 0 || blocked is not null ? Visibility.Visible : Visibility.Collapsed;
        list.Children.Clear();
        if (blocked is { } why) list.Children.Add(Said(why, Theme.You));
        if (rows.Count == 0) return;
        if (offered.Note is { } note) list.Children.Add(Said(note, Theme.Faint));
        for (var i = 0; i < rows.Count; i++)
        {
            if (rows[i].Group is { } group) list.Children.Add(Said(group, Theme.Faint));
            var line = Line(rows[i], i == offered.Index);
            list.Children.Add(line);
            // Brought into view without taking the keys from the field.
            if (i == offered.Index && i > 0) line.StartBringIntoView(new() { AnimationDesired = false });
        }
        if (!rows.Equals(shown)) room.ChangeView(null, 0, null, disableAnimation: true);
        shown = [.. rows];
    }

    private Button Line(Suggestions.Row row, bool on)
    {
        var line = Parts.Row(10, 2, Parts.Text(row.Label, Face.MonoText), row.From is { } from ? Parts.Text(from, Face.Fine, Theme.Faint) : null, Parts.Text(row.Detail, Face.Note, Theme.Dim));
        (line.Padding, line.CornerRadius) = (new(9, 5, 9, 6), Radius.Control);
        if (on) line.Background = Theme.Up2;
        var button = Parts.Bare(line, row.Label, () => offered.Pick(row));
        (button.HorizontalAlignment, button.AllowFocusOnInteraction, button.IsTabStop) = (HorizontalAlignment.Stretch, false, false);
        if (on) AutomationProperties.SetItemStatus(button, L.Text("已选中"));
        return button;
    }

    private static TextBlock Said(string words, Microsoft.UI.Xaml.Media.Brush color)
    {
        var said = Parts.Text(words, Face.Note, color, wrap: true);
        said.Margin = new(9, 5, 9, 3);
        return said;
    }
}
