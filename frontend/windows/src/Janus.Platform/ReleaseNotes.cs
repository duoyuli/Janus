using Janus.Base;

namespace Janus.Platform;

/// <summary>The kinds of change, in the order they are shown.</summary>
public enum ChangeKind { New, Improved, Fixed, Other }

/// <summary>One change: its first sentence, which names the platform (`**Windows** · `) when it is of one alone, and what else is said of it (Markdown both).</summary>
public sealed record Change(string Title, string Detail = "");

public sealed record ChangeGroup(ChangeKind Kind, Many<Change> Changes)
{
    public string Title => Kind switch
    {
        ChangeKind.New => L.Text("新功能"),
        ChangeKind.Improved => L.Text("改进"),
        ChangeKind.Fixed => L.Text("修复"),
        _ => L.Keyed("其他改动", "其他"),
    };
}

/// <summary>What a version changed, as 「更新内容」 shows it. The text is release_notes.py's, from CHANGELOG.md: the changes by kind, each its first sentence on a line and the rest under it,
/// Chinese, then English folded. It comes
/// from the GitHub release for a newer version, where the downloads follow, and from the app's own folder for the one running.</summary>
public static class ReleaseNotes
{
    /// <summary>The changes in <paramref name="raw"/> (Markdown) in one language: without the tags that fold the English on GitHub, and what follows. Notes in one
    /// language only are shown as they are.</summary>
    public static string Text(string raw, bool english)
    {
        // Everything under the rule is about downloading.
        var lines = raw.ReplaceLineEndings("\n").Split('\n').TakeWhile(l => l.Trim() != "---").ToList();
        var fold = lines.FindIndex(l => IsTag(l, "<details>"));
        var mine = fold < 0 ? lines : english ? lines.Skip(fold + 1).TakeWhile(l => !IsTag(l, "</details>")) : lines.Take(fold);
        return string.Join('\n', mine).Trim();
    }

    /// <summary>Whether a line is the one that folds or ends the fold: between comments, so that it is not words of a change.</summary>
    private static bool IsTag(string line, string tag) => line.StartsWith("<!-- -->" + tag, StringComparison.Ordinal);

    /// <summary>The changes in <paramref name="text"/> (`Text`) under each heading, and what is said before the first of them.</summary>
    public static (string Text, Many<ChangeGroup> Groups) Grouped(string text)
    {
        List<string> words = [];
        List<(ChangeKind Kind, List<List<string>> Items)> found = [];
        foreach (var line in text.Split('\n'))
        {
            if (KindOf(line) is { } kind) found.Add((kind, []));
            else if (found.Count == 0) words.Add(line);
            else if (found[^1].Items is var items && (line.StartsWith("- ", StringComparison.Ordinal) || items.Count == 0))
            {
                if (line.Length > 0) items.Add([line.StartsWith("- ", StringComparison.Ordinal) ? line[2..] : line]);
            }
            else items[^1].Add(line.StartsWith("  ", StringComparison.Ordinal) ? line[2..] : line);
        }
        return (string.Join('\n', words).Trim(), [.. found.Where(f => f.Items.Count > 0).Select(f => new ChangeGroup(f.Kind, [.. f.Items.Select(ChangeOf)]))]);
    }

    private static Change ChangeOf(List<string> lines) => new(lines[0].Trim(), string.Join('\n', lines.Skip(1)).Trim());

    /// <summary>The kind a line is the heading of, in either language.</summary>
    private static ChangeKind? KindOf(string line) => line switch
    {
        "### 新功能" or "### New" => ChangeKind.New,
        "### 改进" or "### Improved" => ChangeKind.Improved,
        "### 修复" or "### Fixed" => ChangeKind.Fixed,
        "### 其他" or "### Other" => ChangeKind.Other,
        _ => null,
    };
}
