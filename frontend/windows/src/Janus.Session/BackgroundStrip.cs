using Janus.Base;
using Janus.Design;
using Janus.State;
using Janus.Wire;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;

namespace Janus.Session;

/// <summary>What the chat's agent runs in the background, over the composer: one line while it runs, that opens to each command with how long it has run and what it wrote
/// last. A command its agent can stop alone has a button of its own, on the line itself when there is only that one.</summary>
public sealed partial class BackgroundStrip : View
{
    /// <summary>How many of its last lines each shows where there are several, and the only one: for the newest of all to be in view.</summary>
    private const int Few = 3, Some = 10;

    private readonly RecordModel run;
    private readonly Conversation talk;
    private readonly Dictionary<string, ContentControl> outputs = [];

    public BackgroundStrip(RecordModel run, Conversation talk, Background running, bool open, Action turn)
    {
        (this.run, this.talk) = (run, talk);
        var only = running.Commands.Count == 1 ? running.Commands[0] : null;
        var words = open || only is null ? Parts.Row(8, 1, Parts.Text(running.Title, Face.Note, Theme.Faint), null)
            : Parts.Row(8, 1, Parts.Text(running.Title, Face.Note, Theme.Faint), Parts.Text(only.Text.ReplaceLineEndings(" "), Face.MonoText, Theme.Dim), For(only));
        var fold = Parts.FoldLine(words, running.Title, open, turn);
        if (only is not null) ToolTipService.SetToolTip(fold, only.Text);
        var line = Parts.Row(8, 0, fold, only is null ? null : Stop(only));
        // Long output scrolls in its place and leaves the conversation its room.
        Content = !open ? line : Parts.Column(4, line, new ScrollViewer
        {
            Content = Parts.Column(10, [.. running.Commands.Select(c => One(c, stops: only is null))]), MaxHeight = 260, Padding = new(17, 0, 12, 0),
        });
        if (open) Watch(talk, DrawOutput, nameof(Conversation.Preview));
    }

    private StackPanel One(Background.Command command, bool stops)
    {
        var text = Parts.Text(command.Text, Face.MonoText, Theme.Dim, wrap: true);
        (text.MaxLines, text.TextTrimming, text.IsTextSelectionEnabled) = (3, TextTrimming.CharacterEllipsis, true);
        var output = new ContentControl { HorizontalContentAlignment = HorizontalAlignment.Stretch, IsTabStop = false };
        outputs[command.Id] = output;
        return Parts.Column(4, Parts.Row(8, 0, text, For(command), stops ? Stop(command) : null), output);
    }

    /// <summary>How long it has run, counting.</summary>
    private static TextBlock For(Background.Command command) => Parts.Ticking(() => Format.Dur(Math.Max(0, Format.NowMs() - command.Since)), Face.Note, Theme.Faint);

    /// <summary>It goes from the strip once the server says it is over.</summary>
    private Button? Stop(Background.Command command)
    {
        if (!command.CanStop || !run.Live) return null;
        Button button = null!;
        button = Parts.Named(Parts.Link(L.Text("停止"), async () =>
        {
            button.IsEnabled = false;
            await run.StopBackground(talk, command.Id);
            button.IsEnabled = true;
        }), L.Text($"停止「{command.Text}」"));
        return button;
    }

    private void DrawOutput()
    {
        foreach (var (id, held) in outputs)
        {
            var output = talk.Preview?.Background[id].Str ?? "";
            // Anything else the session writes comes here too: what is selected in one that wrote nothing stays.
            if (held.Content is not null && Equals(held.Tag, output)) continue;
            held.Tag = output;
            held.Content = output.Length == 0 ? Parts.Text(L.Text("还没有输出"), Face.Fine, Theme.Faint) : Tail(output, outputs.Count > 1 ? Few : Some);
        }
    }

    /// <summary>The last lines it wrote, as its terminal ends.</summary>
    private static Border Tail(string output, int shown)
    {
        var lines = output.TrimEnd().Split('\n');
        var text = Parts.Text(string.Join('\n', lines.TakeLast(shown)), Face.MonoText, Theme.Dim);
        text.IsTextSelectionEnabled = true;
        return new()
        {
            Child = Parts.Column(2, lines.Length > shown ? Parts.Text(L.Text("更早的输出没有显示"), Face.Fine, Theme.Faint) : null, text),
            Background = Theme.Up, BorderBrush = Theme.Edge, BorderThickness = new(1), CornerRadius = Radius.Field, Padding = new(10),
        };
    }
}
