using Janus.Base;
using Janus.Markdown;

namespace Janus.Tests;

public sealed class MarkdownTests
{
    private static Many<Span> Words(string text) => Assert.IsType<Block.Paragraph>(Assert.Single(Reader.Read(text))).Words;

    [Fact]
    public void Blocks_are_read_in_order()
    {
        var blocks = Reader.Read("# 标题\n\n说明 `a|b`\n\n| 仓库 | 数 |\n|---|--:|\n| **biz** | 2 |\n\n```bash\ngit push\n\n# 不是标题\n```\n\n---\n\n> 引用");
        Assert.Equal(new Block.Heading(1, [new("标题")]), blocks[0]);
        Assert.Equal(new Block.Paragraph([new("说明 "), new("a|b", Code: true)]), blocks[1]);
        Assert.Equal(new Block.Table([Align.Start, Align.End], [[new("仓库")], [new("数")]], [[[new("biz", Strong: true)], [new("2")]]]), blocks[2]);
        Assert.Equal(new Block.Code("bash", "git push\n\n# 不是标题"), blocks[3]);
        Assert.IsType<Block.Rule>(blocks[4]);
        Assert.Equal(new Block.Quote([new Block.Paragraph([new("引用")])]), blocks[5]);
    }

    [Fact]
    public void A_mermaid_block_is_a_diagram_once_it_is_whole()
    {
        const string drawn = "graph TD\n  A --> B";
        Assert.Equal([new Block.Diagram(drawn)], Reader.Read($"```mermaid\n{drawn}\n```"));
        Assert.Equal([new Block.Diagram(drawn)], Reader.Read($"~~~Mermaid\n{drawn}\n~~~"));
        // Still being written, or of another language.
        Assert.Equal([new Block.Code("mermaid", drawn)], Reader.Read($"```mermaid\n{drawn}"));
        Assert.Equal([new Block.Code("text", drawn)], Reader.Read($"```text\n{drawn}\n```"));
    }

    [Fact]
    public void Lists_keep_their_numbers_their_boxes_and_what_is_in_them()
    {
        var list = Assert.IsType<Block.List>(Assert.Single(Reader.Read("3. 一\n4. 二\n   - [x] 做了\n   - [ ] 没做")));
        Assert.Equal(3, list.From);
        var tasks = Assert.IsType<Block.List>(list.Items[1].Blocks[1]);
        Assert.Null(tasks.From);
        Assert.Equal([true, false], tasks.Items.Select(i => i.Checked));
        Assert.Equal(new Block.Paragraph([new("做了")]), tasks.Items[0].Blocks[0]);
    }

    [Fact]
    public void Chinese_reads_as_chinese()
    {
        Assert.Equal([new("这是"), new("「重点」", Strong: true), new("后面")], Words("这是**「重点」**后面"));
        Assert.Equal("第一行第二行 and more", Reader.Plain(Words("第一行\n第二行\nand\nmore")));
        Assert.Equal("第一行\n第二行", Reader.Plain(Words("第一行  \n第二行")));
    }

    /// <summary>The ways agents write a link to a file whose name holds spaces, brackets or the line in it.</summary>
    [Theory]
    [InlineData("[看](a b.md)", "a b.md")]
    [InlineData("[看](<a b.md>)", "a b.md")]
    [InlineData("[看](a%20b.md)", "a b.md")]
    [InlineData("[看](a b.md \"说明\")", "a b.md")]
    [InlineData("# [看](周 报/第 1 周.md:12)", "周 报/第 1 周.md")]
    [InlineData("- [看](报告 (终稿).md#结论)", "报告 (终稿).md")]
    [InlineData("[看](报告(终稿).md)", "报告(终稿).md")]
    [InlineData("|一|\n|-|\n|[看](a b.MD)|", "a b.MD")]
    public void A_link_names_its_whole_file(string text, string file)
    {
        var target = Reader.Read(text).SelectMany(All).Single(w => w.Text == "看").Target;
        var folder = Path.GetFullPath("/work/books/");
        Assert.Equal(new Janus.State.DocLink.Doc(Path.GetFullPath(Path.Combine(folder, file))), Janus.State.DocLink.Of(folder, target!));

        static IEnumerable<Span> All(Block block) => block switch
        {
            Block.Paragraph p => p.Words,
            Block.Heading h => h.Words,
            Block.List l => l.Items.SelectMany(i => i.Blocks).SelectMany(All),
            Block.Table t => t.Rows.SelectMany(r => r).SelectMany(c => c),
            _ => [],
        };
    }

    /// <summary>Only a Markdown file's name is joined: other words in brackets, an address and code stay as written.</summary>
    [Theory]
    [InlineData("[看](见 图 1)")]
    [InlineData("[看](b c.pdf)")]
    [InlineData("[看](https://example.com/a b.md)")]
    public void Words_in_brackets_are_no_file(string text) => Assert.All(Words(text), w => Assert.Null(w.Target));

    [Fact]
    public void A_link_in_code_stays_as_written()
    {
        Assert.Equal(new("[看](a b.md)", Code: true), Assert.Single(Words("`[看](a b.md)`")));
        Assert.Equal(new Block.Code("", "[看](a b.md)"), Assert.Single(Reader.Read("```\n[看](a b.md)\n```")));
        Assert.Equal(new Block.Code("", "[看](a b.md)"), Assert.Single(Reader.Read("~~~\n[看](a b.md)\n~~~")));
    }

    /// <summary>A reply is what a model wrote after reading who knows what: only the web is gone to from it.</summary>
    [Theory]
    [InlineData("[看](https://example.com/a)", true)]
    [InlineData("[看](file:///C:/Windows/System32/calc.exe)", false)]
    [InlineData("[看](ms-settings:privacy)", false)]
    [InlineData("[看](javascript:alert(1))", false)]
    [InlineData("[看](../a.md)", false)]
    public void Only_an_address_of_the_web_is_a_link(string text, bool link)
    {
        var word = Assert.Single(Words(text));
        Assert.Equal(("看", link), (word.Text, word.Link is not null));
    }

    /// <summary>What is not on the web keeps where it points, for a document that is in a file.</summary>
    [Fact]
    public void A_link_to_a_file_says_where_it_points()
    {
        Assert.Equal([new("看", Target: "../a.md"), new(" 和 "), new("网页", Link: new("https://example.com/"))], Words("[看](../a.md) 和 [网页](https://example.com/)"));
        Assert.Equal(new Block.Picture(new("图", Target: "a.png")), Assert.Single(Reader.Read("![图](a.png)")));
        Assert.Equal(new Block.Picture(new("https://example.com/a.png", Link: new("https://example.com/a.png"))), Assert.Single(Reader.Read("![](https://example.com/a.png)")));
        Assert.Equal(new("图", Target: "a.png"), Words("前面 ![图](a.png)")[1]);
        Assert.Equal("第-1-节api_v2", Reader.Slug("第 1 节：API_v2！"));
    }

    [Fact]
    public void Html_is_words_and_a_comment_nothing()
    {
        Assert.Equal("a<b>c</b>\nd", Reader.Plain(Words("a<b>c</b><br>d")));
        Assert.Empty(Reader.Read("<!-- 给作者的话 -->"));
    }

    /// <summary>A reply is read again at every word: what is before its end stays equal, so it is not drawn again.</summary>
    [Fact]
    public void A_reply_being_written_changes_only_at_its_end()
    {
        const string reply = "先说结论。\n\n- 一\n- 二\n\n```swift\nlet a = 1\nlet b = 2\n```\n\n完。";
        var before = Reader.Read("");
        for (var n = 1; n <= reply.Length; n++)
        {
            var now = Reader.Read(reply[..n]);
            for (var i = 0; i < before.Count - 1; i++) Assert.Equal(before[i], now[i]);
            before = now;
        }
        Assert.Equal(4, before.Count);
    }

    /// <summary>A cell with a bar in it, or a head wider than the line under it: every column says how it is aligned, or drawing it fails.</summary>
    [Theory]
    [InlineData("| 命令 | 说明 |\n|---|--:|\n| ps | grep x | 管道 |", 3)]
    [InlineData("| a | b | c |\n|---|---|\n| 1 | 2 | 3 |", 3)]
    [InlineData("| a | b |\n|---|---|\n| 1 |", 2)]
    [InlineData("| a |\n|---|---|---|\n| 1 | 2 |", 0)]
    public void Every_column_of_a_table_is_aligned(string text, int wide)
    {
        foreach (var table in Reader.Read(text).OfType<Block.Table>())
        {
            Assert.Equal(table.Head.Count, table.Aligned.Count);
            if (wide > 0) Assert.Equal(wide, table.Head.Count);
        }
        if (wide > 0) Assert.IsType<Block.Table>(Assert.Single(Reader.Read(text)));
    }

    /// <summary>Markdig refuses the whole of a text for one part too deep: only that part stays as it is written.</summary>
    [Theory]
    [InlineData(20)]
    [InlineData(200)]
    [InlineData(5000)]
    public void What_is_too_deep_stays_as_it_is_written(int deep)
    {
        var quote = string.Concat(Enumerable.Repeat("> ", deep)) + "深";
        var blocks = Reader.Read($"# 前面\n\n{quote}\n\n```\na\n\nb\n```\n\n**后面**");
        Assert.Equal([new Block.Heading(1, [new("前面")]), new Block.Paragraph([new(quote)]), new Block.Code("", "a\n\nb"), new Block.Paragraph([new("后面", Strong: true)])], blocks);
    }

    /// <summary>Whatever comes, and wherever a reply being written stands: it is read, each piece with its words, and nothing in it stands deeper than a window lays out.</summary>
    [Fact]
    public void Nothing_written_stops_the_reading()
    {
        string[] odd =
        [
            "| 命令 | 说明 |\n|:--|:-:|\n| ps | grep x | 管道 |\n| 一 |\n|||||\n", "|\n|-|\n|", "||\n|--|--|--|\n|||||", "a|b\n-|-\n`x|y`|\\||z", "> | a | b |\n> |---|\n> | 1 | 2 | 3 |",
            string.Concat(Enumerable.Repeat("> ", 150)) + "深", string.Concat(Enumerable.Repeat("- ", 150)) + "深", string.Concat(Enumerable.Range(0, 60).Select(i => new string(' ', 2 * i) + "- 层\n")),
            string.Concat(Enumerable.Repeat("*a ", 150)) + string.Concat(Enumerable.Repeat("b* ", 150)), string.Concat(Enumerable.Repeat("**~~", 90)) + "字" + string.Concat(Enumerable.Repeat("~~**", 90)),
            new string('[', 300) + "字" + string.Concat(Enumerable.Repeat("](a)", 300)), "```\n没有结束\n\n> 引用", "[a](http://[::", "<http://a:99999999/>", "![", "![](", "[x]: ", "- [", "- [x", "999999999. 一\n1. 二", "&#0; &#xD800; \0", "\ud83d", "<a@b>", "<!--", "\r\n|a|b|\r\n|-|\r\n|1|2|\r\n",
        ];
        foreach (var text in odd.Append(string.Join("\n\n", odd.Take(5))))
            for (var n = 0; n <= text.Length; n += text.Length > 200 ? 7 : 1)
                foreach (var piece in Reader.Pieces(text[..n]))
                {
                    Assert.True(piece.Source.Length > 0, text[..n]);
                    Sound(piece.Block, 0);
                }

        static void Sound(Block block, int depth)
        {
            Assert.True(depth <= 16);
            switch (block)
            {
                case Block.Quote q: foreach (var b in q.Blocks) Sound(b, depth + 1); break;
                case Block.List l: foreach (var b in l.Items.SelectMany(i => i.Blocks)) Sound(b, depth + 1); break;
                case Block.Table t: Assert.Equal(t.Head.Count, t.Aligned.Count); break;
            }
        }
    }
}
