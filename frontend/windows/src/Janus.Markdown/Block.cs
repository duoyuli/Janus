using Janus.Base;

namespace Janus.Markdown;

/// <summary>Words in one look, with where a click on them goes.</summary>
public sealed record Span(string Text, bool Strong = false, bool Slanted = false, bool Struck = false, bool Code = false, Uri? Link = null);

public enum Align { Start, Center, End }

/// <summary>An item of a list; <paramref name="Checked"/> for one of a list of tasks.</summary>
public sealed record Item(bool? Checked, Many<Block> Blocks);

/// <summary>A piece of a document as a page draws it. Two that say the same are equal, so of a reply being written only the end is drawn again.</summary>
public abstract record Block
{
    private Block() { }

    public sealed record Heading(int Level, Many<Span> Words) : Block;
    public sealed record Paragraph(Many<Span> Words) : Block;
    /// <summary><paramref name="From"/>: the number it starts with; null for one with dots.</summary>
    public sealed record List(int? From, Many<Item> Items) : Block;
    public sealed record Code(string Language, string Text) : Block;
    public sealed record Quote(Many<Block> Blocks) : Block;
    public sealed record Table(Many<Align> Aligned, Many<Many<Span>> Head, Many<Many<Many<Span>>> Rows) : Block;
    public sealed record Rule : Block;
}
