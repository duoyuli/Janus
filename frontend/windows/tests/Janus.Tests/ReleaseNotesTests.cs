using Janus.Base;
using Janus.Platform;

namespace Janus.Tests;

/// <summary>The Mac app reads the same notes: its cases are in UpdateFlowTests.swift.</summary>
public sealed class ReleaseNotesTests
{
    [Fact]
    public void One_language_shows_without_how_to_install()
    {
        const string zh = "- 改进：默认数字员工有了英文名，`janus employee bind` 两种名字都认。", en = "- Improved: the default digital employees have English names, such as Pony (马化腾).";
        var raw = $"{zh}\r\n\r\n{en}\n\n---\n\n下载 Janus-2026.12.22.dmg，打开后拖进「应用程序」。";
        Assert.Equal(zh, ReleaseNotes.Text(raw, english: false));
        Assert.Equal(en, ReleaseNotes.Text(raw, english: true));
        Assert.Equal("- 修复：更新后停住。", ReleaseNotes.Text("- 修复：更新后停住。\n\n---\n\n下载 Janus-1.dmg", english: true));
        Assert.Equal("", ReleaseNotes.Text("下载 Janus-2026.11.16.dmg，打开。\n\n**Full Changelog**: https://github.com/duoyuli/Janus/compare/a...b", english: false));
        Assert.Equal("", ReleaseNotes.Text("", english: false));
    }

    [Fact]
    public void Changes_are_grouped_by_kind_each_by_its_first_sentence()
    {
        var (text, groups) = ReleaseNotes.Grouped("""
            这一版要先备份。

            - 修复：崩溃。
            - 改进：升级到 v2.1 更快（不用等。真的）。以前要等「下载好。」才行。
              - 小的也快
            - 开发：换了 `a. B`。
            - 新功能：**时间线**，看得到谁在做什么
            - 改进（内部）：少读一次盘。
            """.ReplaceLineEndings("\n"));
        Assert.Equal("这一版要先备份。", text);
        Assert.Equal<ChangeGroup>([
            new(ChangeKind.New, [new("**时间线**，看得到谁在做什么")]),
            new(ChangeKind.Improved, [new("升级到 v2.1 更快（不用等。真的）", "以前要等「下载好。」才行。\n- 小的也快"), new("少读一次盘")]),
            new(ChangeKind.Fixed, [new("崩溃")]),
            new(null, [new("开发：换了 `a. B`")]),
        ], groups);
        Assert.Equal<ChangeGroup>([
            new(ChangeKind.Improved, [new("Tasks redo less", "Gaps in v1.2, e.g. estimates, are told.")]),
            new(ChangeKind.Fixed, [new("macOS asked twice")]),
        ], ReleaseNotes.Grouped("- Improved: tasks redo less. Gaps in v1.2, e.g. estimates, are told.\n- **Fixed**: macOS asked twice.").Groups);
    }

    [Theory]
    [InlineData("- **对话**：可以改名。很快。\n- **值班**：写明时间。")]
    [InlineData("只改了发布流程。")]
    [InlineData("")]
    public void Notes_that_name_no_kind_stay_as_written(string old)
    {
        var (text, groups) = ReleaseNotes.Grouped(old);
        Assert.Equal(old, text);
        Assert.Empty(groups);
    }
}
