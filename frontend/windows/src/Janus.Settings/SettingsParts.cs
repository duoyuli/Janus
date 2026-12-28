using Janus.Base;
using Janus.Design;
using Janus.Wire;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;

namespace Janus.Settings;

/// <summary>What the Agent's row and its editor share.</summary>
internal static class SettingsParts
{
    /// <summary>A word on what needs the person, with the button that does it.</summary>
    public static Border Note(string text, Button? action = null, bool quiet = false) => new()
    {
        Child = Parts.Row(12, 0, Parts.Text(text, Face.Note, wrap: true), action), Background = quiet ? Theme.Up2 : Theme.Alarm, CornerRadius = Radius.Control, Padding = new(10, 8, 10, 8),
    };

    /// <summary>The steps of an Agent's check as the service lists them (`checks`): each recorded one with how it went, and while the check runs the ones still to come.</summary>
    public static StackPanel Checks(Json agent)
    {
        var all = Parts.Column(5);
        foreach (var step in agent["checks"].Array)
        {
            var state = step["state"].Named(CheckStep.Pending);
            FrameworkElement mark = state switch
            {
                CheckStep.Ok => Parts.Symbol(Icon.Check, 12, Theme.Add),
                CheckStep.Failed => Parts.Symbol(Icon.Close, 12, Theme.Del),
                CheckStep.Running => new ProgressRing { Width = 12, Height = 12, MinWidth = 0, MinHeight = 0 },
                _ => new Microsoft.UI.Xaml.Shapes.Ellipse { Width = 6, Height = 6, Stroke = Theme.Faint, StrokeThickness = 1 },
            };
            var detail = Parts.Text(step["detail"].Str, Face.Note, Theme.Dim, wrap: true);
            (detail.MaxLines, detail.TextTrimming, detail.IsTextSelectionEnabled) = (3, TextTrimming.CharacterEllipsis, true);
            var row = Parts.Row(10, 2, new Grid { Width = 14, Children = { mark } }, Parts.Text(step["step"].Str, Face.NoteStrong), detail);
            all.Children.Add(row);
        }
        return all;
    }
}
