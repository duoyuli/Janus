using Janus.Base;
using Janus.Design;
using Janus.State;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Controls;

namespace Janus.People;

/// <summary>Who says what follows, and more of them where the pointer rests: what they do and how they run.</summary>
public static class SpeakerLine
{
    /// <summary>Their face and name, and that they lead when they do; then <paramref name="after"/>.</summary>
    public static StackPanel Of(AppStore store, Speaker who, params ReadOnlySpan<UIElement?> after) =>
        Card(store, who, Parts.Line(8, [new Avatar(store, who.Person, 20), Parts.Text(who.Person.Name, Face.Note, Theme.Dim), who.Leads ? Tag(L.Text("负责人")) : null, .. after]));

    /// <summary><paramref name="on"/> with the card of <paramref name="who"/> under the pointer; none for the person and Janus, of whom there is nothing more to say.</summary>
    public static T Card<T>(AppStore store, Speaker who, T on) where T : FrameworkElement
    {
        if (who.More.Count == 0) return on;
        // What has no ground is not under the pointer between its words.
        if (on is Panel { Background: null } panel) panel.Background = Theme.Clear;
        var tip = new ToolTip { MaxWidth = 340, Padding = new(14, 12, 14, 12) };
        // Made when it is wanted: a long conversation has many of them. Before it opens: there may be no opening one that is empty.
        on.PointerEntered += (_, _) => tip.Content ??= Parts.Column(8,
        [
            Parts.Line(8, new Avatar(store, who.Person, 28), Parts.Text(who.Person.Name, Face.Strong), who.Leads ? Tag(L.Text("负责人")) : null),
            .. who.More.Select((line, i) => Parts.Text(line, Face.Note, i == 0 && who.Duty.Length > 0 ? Theme.Ink : Theme.Faint, wrap: true)),
        ]);
        ToolTipService.SetToolTip(on, tip);
        AutomationProperties.SetHelpText(on, string.Join('\n', who.More));
        return on;
    }

    private static Border Tag(string words) =>
        new() { Child = Parts.Text(words, Face.Fine, Theme.Dim), Background = Theme.Up2, CornerRadius = Radius.Chip, Padding = new(5, 0, 5, 1), VerticalAlignment = VerticalAlignment.Center };
}
