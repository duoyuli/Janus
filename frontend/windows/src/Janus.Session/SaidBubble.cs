using Janus.Base;
using Janus.Design;
using Janus.People;
using Janus.State;
using Janus.Wire;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;

namespace Janus.Session;

/// <summary>What was said to the agent: the person's at the right, on its own ground; what someone handed it over with at the left, under who did.</summary>
public static class SaidBubble
{
    public static StackPanel Of(RecordModel run, Line.Bubble said)
    {
        if (said.By is { } by) return Handed(run, said, by);
        var words = Parts.Text(said.Text, wrap: true);
        (words.IsTextSelectionEnabled, words.LineHeight) = (true, Reading.LineHeight);
        var ground = new Border
        {
            Child = Parts.Column(8, said.Images.Count == 0 ? null : Pictures(run, said.Images), said.Text.Length == 0 ? null : words),
            Background = Theme.Said, BorderBrush = Theme.Edge, BorderThickness = new(1), CornerRadius = Radius.Box, Padding = new(14, 9, 14, 9), MaxWidth = 560, Margin = new(60, 0, 0, 0), HorizontalAlignment = HorizontalAlignment.Right,
        };
        var via = said.Via.Length == 0 ? null : Parts.Text(said.Via, Face.Fine, Theme.Faint);
        if (via is not null) via.HorizontalAlignment = HorizontalAlignment.Right;
        return Parts.Column(3, ground, via);
    }

    private static StackPanel Handed(RecordModel run, Line.Bubble said, HandedBy by)
    {
        // It leads back to the page of that chat. Beside it already, there is nowhere to go.
        FrameworkElement line = by.Back && run.View.From is { } from && run.Panel.Home is null ? Parts.Link(by.Line, () => run.Root.Open(new Screen.Record(from.Id, from.Owner))) : Parts.Text(by.Line, Face.Note, Theme.Dim);
        // A link's own edge goes, so its words begin where a name does.
        if (line is Button) line.Margin = new(-4, 0, 0, 0);
        var words = Parts.Text(said.Text, Face.Note, Theme.Dim, wrap: true);
        words.IsTextSelectionEnabled = true;
        return Parts.Column(6, Parts.Line(8, by.People.Count == 0 ? null : new Avatars(run.Root, by.People, 20, 3), line), new Border
        {
            Child = Parts.Column(8, said.Images.Count == 0 ? null : Pictures(run, said.Images), said.Text.Length == 0 ? null : words, by.Words.Length == 0 ? null : Own(by.Words)),
            Background = Theme.Up, CornerRadius = Radius.Box, Padding = new(14, 9, 14, 9),
        }, said.Via.Length == 0 ? null : Parts.Text(said.Via, Face.Fine, Theme.Faint));
    }

    /// <summary>What the person said themselves, where the steward passed it on.</summary>
    private static StackPanel Own(string words)
    {
        var said = Parts.Text(words, Face.Note, Theme.Dim, wrap: true);
        said.IsTextSelectionEnabled = true;
        return Parts.Column(2, Parts.Text(L.Text("你的原话"), Face.Fine, Theme.Faint), said);
    }

    /// <summary>The pictures of a message, as the service keeps them.</summary>
    internal static Flow Pictures(RecordModel run, Many<string> stored, double size = 96)
    {
        var pictures = new Flow();
        foreach (var image in stored) pictures.Children.Add(ImageFile.Thumb(() => run.Stored(image), L.Text($"图片 {System.IO.Path.GetFileName(image)}"), size));
        return pictures;
    }
}
