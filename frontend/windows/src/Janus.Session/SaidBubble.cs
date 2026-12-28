using Janus.Base;
using Janus.Design;
using Janus.State;
using Janus.Wire;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;

namespace Janus.Session;

/// <summary>What the person said: at the right, on its own ground.</summary>
public static class SaidBubble
{
    public static StackPanel Of(RecordModel run, Line.Bubble said)
    {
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

    /// <summary>The pictures of a message, as the service keeps them.</summary>
    internal static Flow Pictures(RecordModel run, Many<string> stored)
    {
        var pictures = new Flow();
        foreach (var image in stored) pictures.Children.Add(ImageFile.Thumb(() => run.Stored(image), L.Text($"图片 {System.IO.Path.GetFileName(image)}"), 96));
        return pictures;
    }
}
