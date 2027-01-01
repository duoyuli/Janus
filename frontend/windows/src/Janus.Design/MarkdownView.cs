using System.Runtime.InteropServices;
using Janus.Base;
using Janus.Markdown;
using Janus.Platform;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Documents;
using Microsoft.UI.Xaml.Media;
using Microsoft.UI.Xaml.Media.Imaging;
using Windows.Graphics.Imaging;
using Block = Janus.Markdown.Block;
using Span = Janus.Markdown.Span;

namespace Janus.Design;

/// <summary>What a document on disk is beside: what a click on a link there does, and the bytes of a picture there, null when it cannot be read. Both are given the place
/// as the document writes it.</summary>
public sealed record Beside(Action<string> Follow, Func<string, Task<byte[]?>> Picture);

/// <summary>A document as it reads, block under block. Shown again with more at its end, as a reply is while it is written, only what changed is drawn.</summary>
public sealed partial class MarkdownView : UserControl
{
    private readonly KeyedPanel blocks = new();
    private readonly ISystemEffects effects;
    private readonly Brush ink;
    private readonly Face face;
    private readonly Beside? beside;
    private Many<Piece> read = [];

    /// <param name="face">What its paragraphs are set in.</param>
    /// <param name="beside">Null for words that are in no file: only what is on the web is gone to from them.</param>
    public MarkdownView(ISystemEffects effects, Brush? ink = null, Face? face = null, Beside? beside = null)
    {
        (this.effects, this.ink, this.face, this.beside, IsTabStop) = (effects, ink ?? Theme.Ink, face ?? Face.Text, beside, false);
        Content = blocks;
    }

    public void Show(string text) => blocks.Show((read = Reader.Pieces(text)).Select((piece, i) => new Keyed($"{i}", (piece, i == 0), () => Whole(piece, i == 0))));

    /// <summary><paramref name="piece"/> drawn, or as it is written where that fails: the rest of the document, and what comes after it on the page, shows all the same.</summary>
    private FrameworkElement Whole(Piece piece, bool first)
    {
        try { return Draw(piece.Block, first); }
        catch (Exception) { return Draw(Reader.AsWritten(piece.Source), first); }
    }

    /// <summary>Bring the heading a link names to the top of what scrolls the document.</summary>
    public void GoTo(string heading)
    {
        var name = Reader.Slug(heading);
        for (var i = 0; i < read.Count; i++)
        {
            if (read[i].Block is not Block.Heading h || Reader.Slug(Reader.Plain(h.Words)) != name) continue;
            blocks.Children[i].StartBringIntoView(new() { VerticalAlignmentRatio = 0 });
            return;
        }
    }

    private IEnumerable<Keyed> Drawn(Many<Block> read) => read.Select((block, i) => new Keyed($"{i}", (block, i == 0), () => Draw(block, i == 0)));

    private KeyedPanel Column(Many<Block> read)
    {
        var column = new KeyedPanel();
        column.Show(Drawn(read));
        return column;
    }

    private FrameworkElement Draw(Block block, bool first)
    {
        FrameworkElement drawn = block switch
        {
            Block.Heading(var level, var words) => Parts.Heading(Words(words, level switch { 1 => Face.Heading, 2 => Face.Section, _ => Face.Strong })),
            Block.Paragraph(var words) => Words(words),
            Block.List list => List(list),
            Block.Code(var language, var text) => new CodeBox(effects, text, language),
            Block.Diagram(var source) => new DiagramBox(effects, source),
            Block.Quote(var inside) => new Border { Child = Column(inside), BorderBrush = Theme.Line2, BorderThickness = new(2, 0, 0, 0), Padding = new(12, 0, 0, 0) },
            Block.Table table => Table(table),
            Block.Picture(var words) => Picture(words),
            _ => new Border { Height = 1, Background = Theme.Line2 },
        };
        drawn.Margin = new(0, first ? 0 : block is Block.Heading ? Reading.OverHeading : Reading.Block, 0, 0);
        // Code and tables may be wider than a line that reads well.
        if (block is Block.Paragraph or Block.Heading or Block.List) (drawn.MaxWidth, drawn.HorizontalAlignment) = (Reading.Measure, HorizontalAlignment.Left);
        return drawn;
    }

    /// <summary>A link to it, and in its place the picture once it is there. One on the web stays a link: showing it would tell its server that it is read.</summary>
    private Border Picture(Span words)
    {
        var place = new Border { Child = Words([words]), HorizontalAlignment = HorizontalAlignment.Left };
        if (words.Target is { } target && beside is not null) _ = Load(place, target, words.Text, beside);
        return place;
    }

    private static async Task Load(Border place, string target, string said, Beside beside)
    {
        if (await beside.Picture(target) is not { } bytes) return;
        try
        {
            using var stream = new MemoryStream(bytes).AsRandomAccessStream();
            var size = await BitmapDecoder.CreateAsync(stream);
            stream.Seek(0);
            var picture = new BitmapImage();
            // A large one is made only as large as it is drawn, on a screen of twice the points.
            if (size.PixelWidth > Reading.Picture * 2) picture.DecodePixelWidth = (int)Reading.Picture * 2;
            await picture.SetSourceAsync(stream);
            place.Child = Parts.Named(new Image { Source = picture, Stretch = Stretch.Uniform, MaxWidth = Math.Min(size.PixelWidth, Reading.Picture) }, said);
        }
        catch (COMException)
        {
            // Of a kind Windows does not draw: it stays a link.
        }
    }

    private TextBlock Words(Many<Span> words, Face? face = null)
    {
        face ??= this.face;
        var text = Parts.Text("", face, ink, wrap: true);
        (text.IsTextSelectionEnabled, text.VerticalAlignment) = (true, VerticalAlignment.Top);
        if (face == Face.Text) text.LineHeight = Reading.LineHeight;
        var code = new TextHighlighter { Background = Theme.Up2, Foreground = ink };
        var at = 0;
        foreach (var word in words)
        {
            var run = new Run { Text = word.Text };
            if (word.Strong) run.FontWeight = Face.Strong.Weight;
            if (word.Slanted) run.FontStyle = Windows.UI.Text.FontStyle.Italic;
            if (word.Struck) run.TextDecorations = Windows.UI.Text.TextDecorations.Strikethrough;
            if (word.Code)
            {
                (run.FontFamily, run.FontSize) = (Face.Code, face.Size - 1);
                code.Ranges.Add(new(at, word.Text.Length));
            }
            at += word.Text.Length;
            if (word.Link is { } link) Leads($"{link}", () => effects.Open(link));
            else if (word.Target is { } target && beside is not null) Leads(target, () => beside.Follow(target));
            else text.Inlines.Add(run);

            void Leads(string where, Action click)
            {
                var hyperlink = new Hyperlink { Inlines = { run }, Foreground = Theme.Accent };
                hyperlink.Click += (_, _) => click();
                ToolTipService.SetToolTip(hyperlink, where);
                text.Inlines.Add(hyperlink);
            }
        }
        if (code.Ranges.Count > 0) text.TextHighlighters.Add(code);
        return text;
    }

    private Grid List(Block.List list)
    {
        var grid = new Grid { ColumnSpacing = 8, RowSpacing = Reading.Item, ColumnDefinitions = { new() { Width = GridLength.Auto, MinWidth = 14 }, new() } };
        for (var i = 0; i < list.Items.Count; i++)
        {
            var item = list.Items[i];
            grid.RowDefinitions.Add(new() { Height = GridLength.Auto });
            var mark = Parts.Text(item.Checked switch { true => "☑", false => "☐", _ => list.From is { } from ? $"{from + i}." : "•" }, color: Theme.Dim);
            (mark.VerticalAlignment, mark.HorizontalAlignment, mark.LineHeight) = (VerticalAlignment.Top, HorizontalAlignment.Right, Reading.LineHeight);
            if (item.Checked is { } done) AutomationProperties.SetName(mark, done ? L.Text("已完成") : L.Text("未开始"));
            var inside = Column(item.Blocks);
            Grid.SetRow(mark, i);
            Grid.SetRow(inside, i);
            Grid.SetColumn(inside, 1);
            grid.Children.Add(mark);
            grid.Children.Add(inside);
        }
        return grid;
    }

    /// <summary>As wide as what is in it, and moved sideways where that is more than there is room for.</summary>
    private ScrollView Table(Block.Table table)
    {
        var grid = new Grid();
        for (var c = 0; c < table.Head.Count; c++) grid.ColumnDefinitions.Add(new() { Width = GridLength.Auto, MaxWidth = 360 });
        var rows = table.Rows.Prepend(table.Head).ToList();
        for (var r = 0; r < rows.Count; r++)
        {
            grid.RowDefinitions.Add(new() { Height = GridLength.Auto });
            for (var c = 0; c < Math.Min(rows[r].Count, table.Head.Count); c++)
            {
                var words = Words(rows[r][c], r == 0 ? Face.Strong : null);
                words.TextAlignment = table.Aligned[c] switch { Align.Center => TextAlignment.Center, Align.End => TextAlignment.Right, _ => TextAlignment.Left };
                var cell = new Border { Child = words, Padding = new(c == 0 ? 0 : 10, 5, 10, 5), BorderBrush = Theme.Line, BorderThickness = new(0, 0, 0, 1) };
                Grid.SetRow(cell, r);
                Grid.SetColumn(cell, c);
                grid.Children.Add(cell);
            }
        }
        return new Sideways(grid).View;
    }
}

/// <summary>Something wider than the page may be, moved sideways by its bar or a touchpad. The wheel goes on to the page: a `ScrollViewer` here keeps it
/// for itself, and the page stands still while the pointer is on it.</summary>
public sealed class Sideways
{
    public ScrollView View { get; }

    public Sideways(UIElement content) => View = new()
    {
        Content = content, ContentOrientation = ScrollingContentOrientation.Horizontal, HorizontalScrollMode = ScrollingScrollMode.Auto, VerticalScrollMode = ScrollingScrollMode.Disabled,
        VerticalScrollBarVisibility = ScrollingScrollBarVisibility.Hidden, IgnoredInputKinds = ScrollingInputKinds.MouseWheel, HorizontalAlignment = HorizontalAlignment.Left,
    };
}

/// <summary>Code, or what a program said, as it is, with a button that copies it.</summary>
public sealed partial class CodeBox : UserControl
{
    /// <param name="tool">One more button beside the one that copies.</param>
    public CodeBox(ISystemEffects effects, string text, string language = "", Button? tool = null)
    {
        IsTabStop = false;
        var code = Parts.Text(text, Face.MonoText);
        (code.IsTextSelectionEnabled, code.TextTrimming, code.LineHeight) = (true, TextTrimming.None, 20);
        CodeColors.Paint(code, CodeText.Block(text, language));
        var side = new Sideways(code).View;
        side.Padding = new(12, 10, 12, 12);
        var copy = Copies(effects, text);
        // Without a language there is no line for it: the button is beside the code.
        var head = language.Length == 0 ? null : Head(language, tool, copy);
        if (head is null) (copy.VerticalAlignment, copy.Margin) = (VerticalAlignment.Top, new(0, 2, 4, 0));
        Content = new Border { Child = head is null ? Parts.Row(0, 0, side, copy) : Parts.Column(0, head, side), Background = Theme.Up2, CornerRadius = Radius.Field };
    }

    internal static Button Copies(ISystemEffects effects, string text) => Parts.Symbol(Icon.Copy, L.Text("复制代码"), () => effects.Copy(text), Theme.Faint, 12);

    /// <summary>The line over it: what it is written in, and what can be done with it.</summary>
    internal static Grid Head(string language, Button? tool, Button copy)
    {
        var head = Parts.Row(8, 0, Parts.Text(language, Face.Fine, Theme.Faint), tool, copy);
        head.Padding = new(12, 2, 4, 0);
        return head;
    }
}
