using System.Net;
using Janus.Base;
using Janus.State;
using static Janus.Tests.OneThread;

namespace Janus.Tests;

/// <summary>Reading a document, and where the links in it lead.</summary>
public sealed class DocumentTests
{
    private static readonly string Folder = Path.Combine(Path.GetTempPath(), "记 录");
    private static readonly string Doc = Path.Combine(Folder, "计划.md");

    /// <summary>What an agent says in a conversation is in no document: it is seen from the folder it works in.</summary>
    /// <summary>A name can hold what a link reads as its end or as a code.</summary>
    [Theory]
    [InlineData("a#1 100%25.md")]
    [InlineData("第 1 节/b c.md")]
    public void A_file_a_call_named_is_led_to(string name)
    {
        var folder = Path.GetFullPath("/work/books");
        var path = Path.GetFullPath(Path.Combine(folder, name));
        Assert.Equal(new DocLink.Doc(path), DocLink.Of(folder + "/", DocLink.To(folder, name)!));
        Assert.Equal(new DocLink.Doc(path), DocLink.Of(folder + "/", DocLink.To("", path)!));
    }

    [Fact]
    public void A_link_in_a_reply_is_seen_from_the_folder() => Assert.Equal(new DocLink.Doc(Path.GetFullPath("/work/books/a.md")), DocLink.Of("/work/books/", "a.md"));

    [Fact]
    public void A_link_leads_to_a_heading_a_document_or_a_file()
    {
        Assert.Equal(new DocLink.Heading("第 1 节"), DocLink.Of(Doc, "#%E7%AC%AC%201%20%E8%8A%82"));
        Assert.Equal(new DocLink.Heading("a"), DocLink.Of(Doc, "计划.md#a"));
        Assert.Equal(new DocLink.Doc(Path.Combine(Folder, "b c.md")), DocLink.Of(Doc, "./b%20c.md#x"));
        Assert.Equal(new DocLink.Doc(Path.GetFullPath(Path.Combine(Folder, "..", "上.markdown"))), DocLink.Of(Doc, "../上.markdown"));
        Assert.Equal(new DocLink.File(Path.Combine(Folder, "run.exe")), DocLink.Of(Doc, "run.exe"));
        Assert.Equal(new DocLink.File(Path.Combine(Folder, "图.png")), DocLink.Of(Doc, new Uri(Path.Combine(Folder, "图.png")).AbsoluteUri));
    }

    /// <summary>Agents write the line after the file, and `~` for the person's folder.</summary>
    [Fact]
    public void A_line_is_no_part_of_the_name_and_a_tilde_is_the_persons_folder()
    {
        Assert.Equal(new DocLink.Doc(Path.Combine(Folder, "a.md")), DocLink.Of(Doc, "a.md:12"));
        Assert.Equal(new DocLink.File(Path.Combine(Folder, "src", "a.cs")), DocLink.Of(Doc, "src/a.cs:12:3"));
        Assert.Equal(new DocLink.File(Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.UserProfile), "下载", "a.pdf")), DocLink.Of(Doc, "~/下载/a.pdf"));
    }

    /// <summary>An agent wrote the link: another machine is not even asked, as Windows would tell it who the person is, and no app is started by its scheme.</summary>
    [Theory]
    [InlineData(@"\\server\share\a.md")]
    [InlineData("//server/share/a.md")]
    [InlineData("%5C%5Cserver%5Cshare%5Ca.md")]
    [InlineData(@"/\server\share\a.md")]
    [InlineData(@"\%3F%3F\UNC\server\share\a.md")]
    [InlineData("file://server/share/a.md")]
    [InlineData("file:////server/share/a.md")]
    [InlineData("FILE:%5C%5Cserver%5Cshare%5Ca.md")]
    [InlineData("ms-settings:privacy")]
    [InlineData("tel:10086")]
    [InlineData("javascript:alert(1)")]
    [InlineData("a%00.md")]
    [InlineData("#")]
    [InlineData("")]
    public void Some_are_not_gone_to(string target) => Assert.Null(DocLink.Of(Doc, target));

    /// <summary>Elsewhere it is a name in the person's folder, as any with a `\` in it.</summary>
    [Fact]
    public void Nor_is_another_machine_after_a_tilde()
    {
        Assert.SkipUnless(OperatingSystem.IsWindows(), "Windows only");
        Assert.Null(DocLink.Of(Doc, @"~/\\server\share\a.md"));
    }

    /// <summary>In the app's words, not those of .NET, and no fault of the app's to report.</summary>
    [Theory]
    [InlineData("没有.md")]
    [InlineData("没有的文件夹/没有.md")]
    public void A_document_that_is_gone_is_said_to_be(string name) => Run(async () =>
    {
        var path = Path.Combine(Path.GetTempPath(), $"janus-{Guid.NewGuid():N}", name);
        if (!name.Contains('/', StringComparison.Ordinal)) Directory.CreateDirectory(Path.GetDirectoryName(path)!);
        var document = new Document(new FakeService().Store(), DocSource.Local, path);
        await document.Load();
        var said = Assert.IsType<Loadable<string>.Failed>(document.Text).Why;
        Assert.Equal(("找不到「没有.md」，它可能被移走或删除了。", "", Problem.Party.User), (said.Title, said.Fix, said.Owner));
        if (!name.Contains('/', StringComparison.Ordinal)) Directory.Delete(Path.GetDirectoryName(path)!);
    });

    [Fact]
    public void A_linked_file_opens_or_is_shown_and_what_does_not_is_said() => Run(() =>
    {
        var folder = Directory.CreateTempSubdirectory("janus-linked").FullName;
        try
        {
            string At(string name) => Path.Combine(folder, name);
            List<string> onlyShown = ["a.pdf.exe", "页.html", "旧.pdf"];
            foreach (var name in onlyShown.SkipLast(1).Prepend("报告.PDF")) File.WriteAllText(At(name), "");
            Directory.CreateDirectory(At("旧.pdf"));
            var root = new FakeService().Store();
            var effects = (NoEffects)root.Services.Effects;

            Assert.Null(root.GoToFile(At("报告.PDF")));
            Assert.Equal([At("报告.PDF")], effects.Files);
            Assert.Null(effects.Revealed);
            // A folder can be called anything.
            foreach (var name in onlyShown)
            {
                Assert.Null(root.GoToFile(At(name)));
                Assert.Equal(At(name), effects.Revealed);
            }
            Assert.Single(effects.Files);

            Assert.Contains("没有.pdf", root.GoToFile(At("没有.pdf")), StringComparison.Ordinal);
            Assert.Contains("没有.exe", root.GoToFile(At("没有.exe")), StringComparison.Ordinal);
            Assert.Equal((1, At("旧.pdf")), (effects.Files.Count, effects.Revealed));

            effects.HasApp = false;
            Assert.Contains("报告.PDF", root.GoToFile(At("报告.PDF")), StringComparison.Ordinal);
            Assert.Equal(At("报告.PDF"), effects.Revealed);
        }
        finally
        {
            Directory.Delete(folder, true);
        }
        return Task.CompletedTask;
    });

    [Fact]
    public void It_is_read_again_when_asked_and_keeps_what_it_shows_meanwhile() => Run(async () =>
    {
        var service = new FakeService();
        service.Says("/api/runs/r/doc", "# 一");
        var root = service.Store();
        var source = new DocSource(root.Api, "/api/runs/r");
        var document = new Document(root, source, Doc);
        await document.Load();
        Assert.Equal((true, "# 一"), (document.Markdown, document.Text.Value));
        service.Says("/api/runs/r/doc", "# 二");
        var again = document.Load();
        Assert.Equal("# 一", document.Text.Value);
        await again;
        Assert.Equal("# 二", document.Text.Value);
        service.Says("/api/runs/r/doc", """{"message":"文件不在了"}""", HttpStatusCode.NotFound);
        await document.Load();
        Assert.Equal("读取文件失败", document.Text.Problem?.Context);

        // What it links to is asked for through it.
        string? asked = null;
        service.Answers["/api/runs/r/doc/asset"] = ask =>
        {
            asked = Uri.UnescapeDataString(ask.RequestUri!.Query);
            return (HttpStatusCode.OK, "图");
        };
        Assert.NotNull(await source.Picture(Doc, "p.png"));
        Assert.Contains($"doc={Doc}&path=p.png", asked, StringComparison.Ordinal);
        Assert.Equal("图", await (source with { By = Doc }).Text("q.md"));
        Assert.Contains("path=q.md", asked, StringComparison.Ordinal);
        service.Says("/api/runs/r/doc/asset", "{}", HttpStatusCode.Forbidden);
        Assert.Null(await source.Picture(Doc, "p.png"));
    });

    [Fact]
    public void A_file_the_person_picks_is_read_from_this_computer() => Run(async () =>
    {
        using var folder = new Scratch();
        var path = Path.Combine(folder.Path, "笔记.md");
        var document = new Document(new FakeService().Store(), DocSource.Local, path);
        await document.Load();
        Assert.Equal("读取文件失败", document.Text.Problem?.Context);
        await File.WriteAllTextAsync(path, "# 笔记");
        await document.Load();
        Assert.Equal("# 笔记", document.Text.Value);
        Assert.Null(await DocSource.Local.Picture(path, "p.png"));
    });
}
