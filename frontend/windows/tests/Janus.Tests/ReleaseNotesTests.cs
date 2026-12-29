using System.Runtime.CompilerServices;
using Janus.Base;
using Janus.Platform;

namespace Janus.Tests;

/// <summary>The text is what publish_release.py writes for the cases in `backend/testdata/release-notes`; its own test and the Mac app's read the same.</summary>
public sealed class ReleaseNotesTests
{
    [Theory]
    [InlineData("zh", "as it is")]
    [InlineData("en", "as it is")]
    [InlineData("zh", "with Windows' line ends")]
    [InlineData("en", "with Windows' line ends")]
    [InlineData("zh", "from the app's folder")]
    [InlineData("en", "from the app's folder")]
    public void One_language_shows_by_kind_each_change_with_its_platform(string language, string how)
    {
        var (raw, expected) = (File.ReadAllText(Path.Combine(Folder(), "body.md")).ReplaceLineEndings("\n"), Json.Parse(File.ReadAllBytes(Path.Combine(Folder(), "read.json")))[language]);
        if (how == "with Windows' line ends") raw = raw.Replace("\n", "\r\n", StringComparison.Ordinal);
        if (how == "from the app's folder") raw = raw.Split("\n\n---\n")[0];
        var (text, groups) = ReleaseNotes.Grouped(ReleaseNotes.Text(raw, english: language == "en"));
        Assert.Equal(expected["text"].Str, text);
        Assert.Equal(expected["groups"].Array.Select(g => (g["kind"].Str, string.Join('|', g["changes"].Array.Select(c => c.Str)))),
            groups.Select(g => (g.Kind.ToString().ToLowerInvariant(), string.Join('|', g.Changes))));
        Assert.Equal(4, groups.Count);
    }

    private static string Folder([CallerFilePath] string here = "") => Path.Combine(Path.GetDirectoryName(here)!, "..", "..", "..", "..", "backend", "testdata", "release-notes");

    [Fact]
    public void Notes_in_one_language_show_in_the_other_too() =>
        Assert.Equal("### 修复\n\n- 更新后停住。", ReleaseNotes.Text("### 修复\n\n- 更新后停住。\n\n---\n\n## 下载", english: true));

    [Theory]
    [InlineData("只改了发布流程。")]
    [InlineData("")]
    public void Words_under_no_heading_stay_as_written(string said)
    {
        var (text, groups) = ReleaseNotes.Grouped(ReleaseNotes.Text(said, english: false));
        Assert.Equal(said, text);
        Assert.Empty(groups);
    }

    /// <summary>2026.12.29 was released with each change's first sentence on a line of its own: it is still one change, all of it read.</summary>
    [Fact]
    public void Notes_of_2026_12_29_still_read()
    {
        var group = Assert.Single(ReleaseNotes.Grouped("### 修复\n\n- **Windows** · 会留着  \n  以前看不到。\n- 点得开").Groups);
        Assert.Equal(["**Windows** · 会留着  \n以前看不到。", "点得开"], group.Changes);
    }
}
