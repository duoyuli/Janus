using System.Text.RegularExpressions;
using Markdig;
using Markdig.Helpers;
using Markdig.Parsers;
using Markdig.Renderers;
using Markdig.Syntax;

namespace Janus.Markdown;

/// <summary>A link to a Markdown file with a space in its name, as agents write it (`[x](a b.md)`): CommonMark ends a destination at a space, so the name is put in `&lt;&gt;`
/// before the words of a block are read. Code is left as it is.</summary>
internal sealed partial class SpacedNames : IMarkdownExtension
{
    [GeneratedRegex("""(`+).*?\1(?!`)|(?<=\]\([ \t]*)(?![A-Za-z][A-Za-z0-9+.-]+:)(?<name>(?:[^()<>"]|\([^()]*\))*?[ \t](?:[^()<>"]|\([^()]*\))*?\.(?:md|markdown)(?::\d+){0,2}(?:\#[^()\s]*)?)(?=[ \t]*(?:[ \t]["'].*)?\))""", RegexOptions.IgnoreCase)]
    private static partial Regex Names();

    public void Setup(MarkdownPipelineBuilder pipeline)
    {
        if (pipeline.BlockParsers.Find<ParagraphBlockParser>() is { } words) words.Closed += Join;
        if (pipeline.BlockParsers.Find<HeadingBlockParser>() is { } heading) heading.Closed += Join;
    }

    public void Setup(MarkdownPipeline pipeline, IMarkdownRenderer renderer) { }

    private static void Join(BlockProcessor processor, Markdig.Syntax.Block block)
    {
        if (block is not LeafBlock { Lines.Lines: { } lines } leaf) return;
        for (var i = 0; i < leaf.Lines.Count; i++)
        {
            var line = lines[i].Slice.ToString();
            if (!line.Contains("](", StringComparison.Ordinal)) continue;
            var joined = Names().Replace(line, m => m.Groups["name"].Success ? $"<{m.Value.Trim()}>" : m.Value);
            if (joined != line) lines[i].Slice = new StringSlice(joined, lines[i].Slice.NewLine);
        }
    }
}
