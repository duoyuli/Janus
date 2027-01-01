using Janus.Base;
using Janus.Platform;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Media;

namespace Janus.Design;

/// <summary>A Mermaid code block: the picture once it is drawn, and its source until then, where it cannot be drawn and where the person asks for it.</summary>
public sealed partial class DiagramBox : UserControl
{
    private readonly ISystemEffects effects;
    private readonly string source;
    private CancellationTokenSource? looked;
    /// <summary>What was last drawn, kept while it is drawn again in the other colors.</summary>
    private DiagramPicture? picture;
    private bool asWritten;

    public DiagramBox(ISystemEffects effects, string source)
    {
        (this.effects, this.source, IsTabStop) = (effects, source, false);
        picture = effects.Diagrams?.Drawn(source, ActualTheme == ElementTheme.Dark);
        Show();
        Loaded += (_, _) => _ = Draw();
        Unloaded += (_, _) => looked?.Cancel();
        ActualThemeChanged += (_, _) => _ = Draw();
    }

    private async Task Draw()
    {
        looked?.Cancel();
        var stop = looked = new();
        if (effects.Diagrams is not { } diagrams || await diagrams.Draw(source, ActualTheme == ElementTheme.Dark, stop.Token) is not { } drawn) return;
        if (stop.IsCancellationRequested || ReferenceEquals(drawn, picture)) return;
        picture = drawn;
        Show();
    }

    private void Show()
    {
        if (picture is not { } drawn || asWritten)
        {
            Content = new CodeBox(effects, source, "mermaid", picture is null ? null : Turn(Icon.View, L.Text("显示图")));
            return;
        }
        var image = ImageFile.Whole(drawn.Png, L.Text("Mermaid 图"), drawn.Width);
        image.HorizontalAlignment = HorizontalAlignment.Left;
        image.Margin = new(12, 0, 12, 12);
        Content = new Border
        {
            Child = Parts.Column(0, CodeBox.Head("mermaid", Turn(Icon.Files, L.Text("显示源码")), CodeBox.Copies(effects, source)), image),
            Background = Theme.Up, BorderBrush = Theme.Line, BorderThickness = new(1), CornerRadius = Radius.Field,
        };
    }

    private Button Turn(Icon icon, string label) => KeyedPanel.Renamed(Parts.Symbol(icon, label, () =>
    {
        asWritten = !asWritten;
        Show();
    }, Theme.Faint, 12), "turn");
}
