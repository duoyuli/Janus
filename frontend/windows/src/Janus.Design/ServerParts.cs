using Janus.Base;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Media;

namespace Janus.Design;

/// <summary>What the resource library and a session's own panel both show of an MCP server, as the service worded it.</summary>
public static partial class Parts
{
    /// <summary>Beside a server's name while it prepares or after it failed (`warmStatus.badge`); null when there is nothing to say.</summary>
    public static UIElement? WarmBadge(Json badge)
    {
        if (badge.IsNull) return null;
        var tone = badge["tone"].Named(Tone.Gray);
        return tone == Tone.Red ? Text(badge["text"].Str, Face.Note, tone.Brush()) : Tag(badge["text"].Str, tone);
    }

    /// <summary>How preparing a server went (`warmStatus`), and 「重新准备」 where it can be started again.</summary>
    public static Grid WarmLine(Json status, Action rewarm)
    {
        var tone = status["tone"].Named(Tone.Gray);
        return Row(8, 0, Copied(status["text"].Str, tone == Tone.Gray ? Theme.Dim : tone.Brush()), status["rewarm"].Truthy ? Link(L.Text("重新准备"), rewarm) : null);
    }

    /// <summary>The tools a server listed the last time it ran, folded under their count, each with what it says of itself; null for none.</summary>
    public static StackPanel? ServerTools(Json server, bool open, Action<bool> turned) =>
        server["tools"].Array.Count == 0 ? null : Fold(() => Text(server["toolsTitle"].Str, Face.Note, Theme.Dim), server["toolsTitle"].Str, open, turned, () =>
        {
            var tools = Column(3);
            foreach (var tool in server["tools"].Array)
            {
                var says = Copied(tool["description"].Str, Theme.Faint);
                (says.MaxLines, says.TextTrimming) = (2, TextTrimming.CharacterEllipsis);
                tools.Children.Add(Row(8, 1, Text(tool["name"].Str, Face.MonoText), says));
            }
            return tools;
        });

    /// <summary>A line that can be copied out.</summary>
    public static TextBlock Copied(string words, Brush color)
    {
        var line = Text(words, Face.Note, color, wrap: true);
        line.IsTextSelectionEnabled = true;
        return line;
    }
}
