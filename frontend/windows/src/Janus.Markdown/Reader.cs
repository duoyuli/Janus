using Janus.Base;
using Markdig;
using Markdig.Extensions.Tables;
using Markdig.Extensions.TaskLists;
using Markdig.Syntax;
using Markdig.Syntax.Inlines;

namespace Janus.Markdown;

/// <summary>Reads what agents and people write: CommonMark with tables, lists of tasks, bare links and struck words, and with the Chinese reading of
/// `**` and line ends. HTML is shown as it is written and never acted on.</summary>
public static class Reader
{
    private static readonly MarkdownPipeline Pipeline =
        new MarkdownPipelineBuilder().UseCjkFriendlyEmphasis().UseEmphasisExtras(Markdig.Extensions.EmphasisExtras.EmphasisExtraOptions.Strikethrough).UsePipeTables().UseTaskLists().UseAutoLinks().Use<SpacedNames>().Build();

    /// <summary>How deep quotes, lists and looks may stand in each other: far more than anyone writes, and few enough for the window to lay out. What is deeper is shown as it is written.</summary>
    private const int Deepest = 16;

    public static Many<Block> Read(string text) => [.. Pieces(text).Select(p => p.Block)];

    /// <summary>The blocks of <paramref name="text"/>, each with what was written for it, to be shown where the block cannot be. Whatever is written, this reads it.</summary>
    public static Many<Piece> Pieces(string text)
    {
        try { return Parsed(text); }
        catch (Exception) // Markdig gives up on the whole for one part of it: only that part stays as it is written.
        {
            return [.. Apart(text).SelectMany(part =>
            {
                try { return Parsed(part); }
                catch (Exception) { return [new(AsWritten(part), part)]; }
            })];
        }
    }

    /// <summary>Words as they are written, none of them read as a mark.</summary>
    public static Block AsWritten(string source) => new Block.Paragraph([new(source.Trim('\n', '\r'))]);

    private static Many<Piece> Parsed(string text)
    {
        var pieces = new List<Piece>();
        foreach (var block in Markdig.Markdown.Parse(text, Pipeline))
        {
            var from = Math.Clamp(block.Span.Start, 0, text.Length);
            var source = text[from..Math.Clamp(block.Span.End + 1, from, text.Length)];
            if (Deep(block, block is QuoteBlock or ListBlock ? 1 : 0)) pieces.Add(new(AsWritten(source), source));
            else if (One(block) is { } read) pieces.Add(new(read, source));
        }
        return [.. pieces];
    }

    /// <summary>Whether something in <paramref name="of"/> stands deeper than <see cref="Deepest"/>. It goes no deeper than that itself.</summary>
    private static bool Deep(MarkdownObject of, int depth) => depth > Deepest || of switch
    {
        // An item is no step of its own, nor are the rows and cells of a table.
        ContainerBlock inner => inner.Any(b => Deep(b, depth + (b is QuoteBlock or ListBlock ? 1 : 0))),
        LeafBlock { Inline: { } words } => Deep(words, 0),
        ContainerInline looks => looks.Any(i => Deep(i, depth + (i is ContainerInline ? 1 : 0))),
        _ => false,
    };

    /// <summary>The parts of <paramref name="text"/> between its empty lines; code between fences stays whole.</summary>
    private static IEnumerable<string> Apart(string text)
    {
        var (part, fence) = (new List<string>(), "");
        foreach (var line in text.Split('\n'))
        {
            var bare = line.Trim();
            if (fence.Length == 0 && bare.Length == 0)
            {
                if (part.Count > 0) yield return string.Join('\n', part);
                part.Clear();
                continue;
            }
            if (fence.Length > 0) fence = bare.StartsWith(fence, StringComparison.Ordinal) ? "" : fence;
            else if (bare.StartsWith("```", StringComparison.Ordinal) || bare.StartsWith("~~~", StringComparison.Ordinal)) fence = bare[..3];
            part.Add(line);
        }
        if (part.Count > 0) yield return string.Join('\n', part);
    }

    /// <summary>The text without its marks, for where there is one line for it.</summary>
    public static string Plain(IEnumerable<Span> words) => string.Concat(words.Select(w => w.Text));

    private static Many<Block> Blocks(ContainerBlock of) => [.. of.Select(One).OfType<Block>()];

    private static Block? One(Markdig.Syntax.Block block) => block switch
    {
        HeadingBlock h => new Block.Heading(h.Level, Words(h.Inline)),
        FencedCodeBlock { ClosingFencedCharCount: > 0 } f when string.Equals(f.Info, "mermaid", StringComparison.OrdinalIgnoreCase) => new Block.Diagram(f.Lines.ToString()),
        FencedCodeBlock f => new Block.Code(f.Info ?? "", f.Lines.ToString()),
        CodeBlock c => new Block.Code("", c.Lines.ToString()),
        // A comment is for whoever reads the source.
        HtmlBlock html => html.Type == HtmlBlockType.Comment ? null : new Block.Paragraph([new(html.Lines.ToString())]),
        ThematicBreakBlock => new Block.Rule(),
        QuoteBlock q => new Block.Quote(Blocks(q)),
        ListBlock l => new Block.List(l.IsOrdered ? int.TryParse(l.OrderedStart, out var from) ? from : 1 : null, [.. l.OfType<ListItemBlock>().Select(ItemOf)]),
        Table t => TableOf(t),
        LinkReferenceDefinitionGroup => null,
        ParagraphBlock { Inline: { FirstChild: LinkInline { IsImage: true, NextSibling: null } picture } } when !string.IsNullOrEmpty(picture.Url) => PictureOf(picture),
        LeafBlock { Inline: { } inline } => new Block.Paragraph(Words(inline)),
        ContainerBlock inner => new Block.Quote(Blocks(inner)),
        _ => null,
    };

    private static Block.Picture PictureOf(LinkInline picture) =>
        new(To(new(Plain(Words(picture)) is { Length: > 0 } said ? said : picture.Url!), picture.Url));

    /// <summary>What a heading is linked to by (`#…`), given it or the link: GitHub's rule, close enough within one document.</summary>
    public static string Slug(string heading) =>
        string.Concat(heading.ToLowerInvariant().Where(c => c is ' ' or '-' or '_' || char.IsLetterOrDigit(c))).Replace(' ', '-');

    private static Item ItemOf(ListItemBlock item) =>
        new(item.FirstOrDefault() is ParagraphBlock { Inline.FirstChild: TaskList task } ? task.Checked : null, Blocks(item));

    private static Block.Table TableOf(Table table)
    {
        var rows = table.OfType<TableRow>().Select(r => (r.IsHeader, Cells: (Many<Many<Span>>)[.. r.OfType<TableCell>().Select(Cell)])).ToList();
        var wide = rows.Count == 0 ? 0 : rows[0].Cells.Count;
        // A row with more cells than the line under the head widens the table: what that line says nothing of starts at the left.
        var aligned = table.ColumnDefinitions.Select(c => c.Alignment switch { TableColumnAlign.Center => Align.Center, TableColumnAlign.Right => Align.End, _ => Align.Start });
        return new(
            [.. aligned.Concat(Enumerable.Repeat(Align.Start, wide)).Take(wide)],
            [.. rows.Where(r => r.IsHeader).SelectMany(r => r.Cells)], [.. rows.Where(r => !r.IsHeader).Select(r => r.Cells)]);
    }

    private static Many<Span> Cell(TableCell cell) => [.. cell.OfType<ParagraphBlock>().SelectMany(p => Words(p.Inline))];

    // MARK: Words

    private static Many<Span> Words(ContainerInline? inline)
    {
        var made = new List<Span>();
        if (inline is not null) Add(inline, new(""), made);
        // The space after a task's box, and what a line ended with.
        if (made.Count > 0) made[0] = made[0] with { Text = made[0].Text.TrimStart(' ') };
        return [.. made.Where(s => s.Text.Length > 0)];
    }

    private static void Add(ContainerInline inline, Span look, List<Span> made)
    {
        foreach (var piece in inline)
        {
            switch (piece)
            {
                case LiteralInline l: Put(l.Content.ToString()); break;
                case CodeInline c: made.Add(look with { Text = c.Content, Code = true }); break;
                case HtmlEntityInline e: Put(e.Transcoded.ToString()); break;
                case HtmlInline h: Put(h.Tag is "<br>" or "<br/>" or "<br />" ? "\n" : h.Tag); break;
                case AutolinkInline a: made.Add(look with { Text = a.Url, Link = Safe(a.IsEmail ? "mailto:" + a.Url : a.Url) }); break;
                case LineBreakInline end: Put(end.IsHard ? "\n" : Joint(made, end.NextSibling)); break;
                case LinkInline { IsImage: true } i: Add(i, To(look, i.Url), made); break;
                case LinkInline a: Add(a, To(look, a.Url), made); break;
                case EmphasisInline { DelimiterChar: '~' } s: Add(s, look with { Struck = true }, made); break;
                case EmphasisInline s: Add(s, s.DelimiterCount == 1 ? look with { Slanted = true } : look with { Strong = true }, made); break;
                case ContainerInline c: Add(c, look, made); break;
            }
        }

        void Put(string text)
        {
            if (made is [.., { Code: false } last] && last with { Text = "" } == look with { Text = "" }) made[^1] = last with { Text = last.Text + text };
            else if (text.Length > 0) made.Add(look with { Text = text });
        }
    }

    /// <summary>What a line that merely ended stands for: a space, but nothing between two Chinese characters.</summary>
    private static string Joint(List<Span> made, Inline? next)
    {
        while (next is ContainerInline { FirstChild: { } inside }) next = inside;
        var after = next is LiteralInline { Content.Length: > 0 } l ? l.Content.ToString()[0] : ' ';
        var before = made is [.., { Text.Length: > 0 } last] ? last.Text[^1] : ' ';
        return Chinese(before) && Chinese(after) ? "" : " ";
    }

    private static bool Chinese(char c) => c is >= '\u2E80' and <= '\u9FFF' or >= '\uF900' and <= '\uFAFF' or >= '\uFF00' and <= '\uFFEF';

    private static Span To(Span words, string? url) => Safe(url) is { } link ? words with { Link = link } : words with { Target = string.IsNullOrEmpty(url) ? null : url };

    /// <summary>Only an address of the web or of a person is gone to: what an agent wrote does not start a program or open a file.</summary>
    private static Uri? Safe(string? url)
    {
        if (!Uri.TryCreate(url, UriKind.Absolute, out var uri)) return null;
        return uri.Scheme is "http" or "https" or "mailto" ? uri : null;
    }
}
