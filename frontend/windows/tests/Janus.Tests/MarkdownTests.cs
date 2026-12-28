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
}
