using Janus.Platform;

namespace Janus.Tests;

/// <summary>What opens in another app: by the menu of a document's window, and by a click on a link.</summary>
public sealed class OwnAppTests
{
    [Theory]
    [InlineData(@"C:\工作\报告 1.pdf")]
    [InlineData(@"C:\work\a.b\表.XLSX")]
    [InlineData("/work/a.png")]
    [InlineData(@"C:\work\run.exe.txt")]
    public void A_file_that_only_shows_something_opens(string path) => Assert.True(OwnApp.Opens(path));

    [Theory]
    [InlineData("exe")]
    [InlineData("EXE")]
    [InlineData("com")]
    [InlineData("scr")]
    [InlineData("bat")]
    [InlineData("cmd")]
    [InlineData("ps1")]
    [InlineData("vbs")]
    [InlineData("js")]
    [InlineData("wsf")]
    [InlineData("hta")]
    [InlineData("msi")]
    [InlineData("msc")]
    [InlineData("cpl")]
    [InlineData("reg")]
    [InlineData("lnk")]
    [InlineData("url")]
    [InlineData("pif")]
    [InlineData("chm")]
    [InlineData("jar")]
    [InlineData("py")]
    [InlineData("docm")]
    [InlineData("xls")]
    [InlineData("settingcontent-ms")]
    [InlineData("appref-ms")]
    [InlineData("iso")]
    // Windows leaves these out of the name it looks for.
    [InlineData("exe.")]
    [InlineData("exe ")]
    [InlineData("pdf.exe")]
    [InlineData("pdf.lnk")]
    [InlineData("exe:x.pdf")]
    [InlineData("new-kind")]
    [InlineData("")]
    public void One_that_may_run_does_not(string kind) 
    {
        Assert.False(OwnApp.Opens($@"C:\work\报告.{kind}"));
        Assert.False(OwnApp.OpensLinked($@"C:\work\报告.{kind}"));
    }

    [Theory]
    [InlineData("")]
    [InlineData(@"C:\work\pdf")]
    [InlineData(@"C:\work.pdf\run")]
    [InlineData(@"\\server\share\a.pdf")]
    [InlineData("//server/share/a.pdf")]
    [InlineData(@"\\?\UNC\server\share\a.pdf")]
    [InlineData(@"\??\UNC\server\share\a.pdf")]
    public void Nor_one_without_a_kind_or_on_another_machine(string path) 
    {
        Assert.False(OwnApp.Opens(path));
        Assert.False(OwnApp.OpensLinked(path));
    }

    [Theory]
    [InlineData("pdf")]
    [InlineData("PDF")]
    [InlineData("png")]
    [InlineData("jpg")]
    [InlineData("Jpeg")]
    [InlineData("gif")]
    [InlineData("webp")]
    [InlineData("bmp")]
    [InlineData("tif")]
    [InlineData("tiff")]
    [InlineData("heic")]
    [InlineData("exe.pdf")]
    public void A_click_on_a_link_opens_a_PDF_or_a_picture(string kind)
    {
        Assert.True(OwnApp.OpensLinked($@"C:\工作\报告 1.{kind}"));
        Assert.True(OwnApp.Opens($@"C:\工作\报告 1.{kind}"));
    }

    /// <summary>The menu says that it opens the file; a link in an agent's words may say anything.</summary>
    [Theory]
    [InlineData("html")]
    [InlineData("svg")]
    [InlineData("docx")]
    [InlineData("xlsx")]
    [InlineData("txt")]
    [InlineData("mp4")]
    [InlineData("mp3")]
    public void Any_other_kind_opens_from_the_menu_only(string kind)
    {
        Assert.True(OwnApp.Opens($@"C:\work\报告.{kind}"));
        Assert.False(OwnApp.OpensLinked($@"C:\work\报告.{kind}"));
    }
}
