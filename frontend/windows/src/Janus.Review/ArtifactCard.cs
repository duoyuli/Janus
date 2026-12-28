using Janus.Base;
using Janus.Design;
using Janus.State;
using Janus.Wire;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;

namespace Janus.Review;

/// <summary>The card of a published version, as the server words it: what it is, its files and size, whether a newer one came since. 「打开」 opens its newest version in the
/// browser, where the person comments on it; beside it are the links for other devices, on a system where they are let in.</summary>
public sealed partial class ArtifactCard : UserControl
{
    private readonly IRecord record;
    private bool asking;

    public ArtifactCard(IRecord record, ArtifactLine card)
    {
        (this.record, IsTabStop) = (record, false);
        var title = Words(card.Title, 2, Face.Strong, Theme.Ink);
        Button? devices = null;
        // Where the service lets no other device in, no link would open there.
        if (record.Root.Has("otherDevices")) devices = Parts.Symbol(Icon.Phone, L.Text("在别的设备上打开"), () => _ = Devices(devices!, card.Artifact));
        var open = Parts.Plain(L.Text("打开"), () => _ = record.Root.OpenArtifact(record.Path, card.Artifact));
        var foot = Parts.Row(8, 1, Parts.Text(card.Meta, Face.Note, Theme.Faint), card.Status.Length > 0 ? Parts.Text(card.Status, Face.Note, Theme.Dim) : null);
        Content = new Border
        {
            Child = Parts.Column(4, Parts.Row(8, 0, title, devices, open), card.Description.Length > 0 ? Words(card.Description, 3, Face.Note, Theme.Dim) : null, foot),
            Background = Theme.Pane, BorderBrush = Theme.Line, BorderThickness = new(1), CornerRadius = Radius.Pane, Padding = new(14, 10, 12, 12),
        };
        Parts.Named(this, card.Title);
    }

    private static TextBlock Words(string text, int lines, Face face, Microsoft.UI.Xaml.Media.Brush color)
    {
        var words = Parts.Text(text, face, color, wrap: true);
        (words.MaxLines, words.TextTrimming) = (lines, TextTrimming.CharacterEllipsis);
        return words;
    }

    private async Task Devices(Button under, string artifact)
    {
        if (asking) return;
        asking = true;
        try
        {
            if (await record.Root.LinksOf(record.Path, artifact) is { } links && under.IsLoaded) Popover.Open(under, 360, _ => Links(links));
        }
        finally { asking = false; }
    }

    /// <summary>Which network each is for, and 「复制链接」. The browser on this computer needs none of them.</summary>
    private StackPanel Links(ArtifactLinks links)
    {
        var column = Parts.Column(10, Parts.Text(L.Text("在别的设备上打开"), Face.Strong), Parts.Text(links.About, Face.Note, Theme.Dim, wrap: true));
        foreach (var link in links.List)
        {
            var host = Parts.Text(link.Host, Face.Note, Theme.Dim);
            ToolTipService.SetToolTip(host, link.Url);
            var copy = Parts.Named(Parts.Plain(L.Text("复制链接"), () => record.Root.Copy(link)), L.Text($"复制链接，{link.Network}，{link.Host}"));
            column.Children.Add(new Border { Height = 1, Background = Theme.Line });
            column.Children.Add(Parts.Row(12, 0, Parts.Column(2, Parts.Text(link.Network, Face.Note), host), copy));
        }
        column.Padding = new(8);
        return column;
    }
}
