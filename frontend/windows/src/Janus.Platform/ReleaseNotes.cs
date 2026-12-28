using System.Text.RegularExpressions;
using Janus.Base;

namespace Janus.Platform;

/// <summary>The kinds of change CHANGELOG.md starts its items with, in the order they are shown.</summary>
public enum ChangeKind { New, Improved, Fixed }

/// <summary>One change: its first sentence, and what else is said of it (Markdown both).</summary>
public sealed record Change(string Title, string Detail = "");

/// <summary>The changes of one kind; of none of them (`开发：`, `安全：`) when there is no kind.</summary>
public sealed record ChangeGroup(ChangeKind? Kind, Many<Change> Changes)
{
    public string Title => Kind switch
    {
        ChangeKind.New => L.Text("新功能"),
        ChangeKind.Improved => L.Text("改进"),
        ChangeKind.Fixed => L.Text("修复"),
        _ => L.Text("其他"),
    };
}

/// <summary>What a version changed, as 「更新内容」 shows it. The text comes from CHANGELOG.md, Chinese then English: from the GitHub release for a newer version, where
/// how to install it follows under a rule, and from the app's own folder for the one running.</summary>
public static partial class ReleaseNotes
{
    /// <summary>How the parts start that say no change: the first releases had no rule, only how to install, and GitHub's link.</summary>
    private static readonly string[] NoChange = ["下载 Janus-", "Download Janus-", "**Full Changelog**"];

    /// <summary>The changes in <paramref name="raw"/> (Markdown) in one language, without how to install it and GitHub's own links. Notes in one language only are shown as they are.</summary>
    public static string Text(string raw, bool english)
    {
        List<List<string>> parts = [[]];
        // Everything under the rule is about installing.
        foreach (var line in raw.ReplaceLineEndings("\n").Split('\n').TakeWhile(l => l.Trim() != "---"))
            if (string.IsNullOrWhiteSpace(line)) parts.Add([]);
            else parts[^1].Add(line);
        var all = parts.Where(p => p.Count > 0).Select(p => string.Join('\n', p))
            .Where(p => !NoChange.Any(start => p.StartsWith(start, StringComparison.Ordinal))).ToList();
        var mine = all.Where(p => IsEnglish(p) == english).ToList();
        return string.Join("\n\n", mine.Count == 0 ? all : mine);
    }

    /// <summary>More words in Latin letters than Chinese characters: a name or a command in the other language does not outweigh the sentence it is in.</summary>
    private static bool IsEnglish(string text) => Word().Count(text) > text.Count(c => c is >= '\u4E00' and <= '\u9FFF');

    /// <summary>The changes in <paramref name="text"/> (`Text`) by kind, those of no kind last, and the text that comes with them. Notes that name no kind, as older ones do, are all text.</summary>
    public static (string Text, Many<ChangeGroup> Groups) Grouped(string text)
    {
        List<string> words = [];
        List<List<string>> items = [];
        var after = "";
        foreach (var line in text.Split('\n'))
        {
            if (line.StartsWith("- ", StringComparison.Ordinal)) items.Add([line[2..]]);
            else if (items.Count == 0 || after.Length == 0 && !line.StartsWith(' ')) words.Add(line);
            else items[^1].Add(line.StartsWith("  ", StringComparison.Ordinal) ? line[2..] : line);
            after = line;
        }
        var found = items.Select(lines =>
        {
            var (kind, first) = KindOf(lines[0]);
            var (title, rest) = FirstSentence(first);
            return (Kind: kind, Change: new Change(title, string.Join('\n', lines.Skip(1).Prepend(rest)).Trim()));
        }).ToList();
        if (found.All(f => f.Kind is null)) return (text, []);
        return (string.Join('\n', words).Trim(), [.. found.GroupBy(f => f.Kind).OrderBy(g => g.Key is { } kind ? (int)kind : int.MaxValue).Select(g => new ChangeGroup(g.Key, [.. g.Select(f => f.Change)]))]);
    }

    /// <summary>The kind an item starts with and the item without it; an item of no kind as it is.</summary>
    private static (ChangeKind? Kind, string Said) KindOf(string item)
    {
        if (Start().Match(item) is not { Success: true } start) return (null, item);
        var kind = start.Groups["new"].Success ? ChangeKind.New : start.Groups["improved"].Success ? ChangeKind.Improved : ChangeKind.Fixed;
        var rest = item[start.Length..];
        // "Fixed: a crash." starts a line of its own now; a name in its own case (macOS) stays.
        var name = string.Concat(rest.TakeWhile(char.IsLetter));
        return (kind, name.Length > 0 && !name.Any(char.IsUpper) ? char.ToUpperInvariant(rest[0]) + rest[1..] : rest);
    }

    /// <summary>The first sentence of <paramref name="text"/> without its full stop, and the rest: a stop inside brackets, quotes, code or bold ends nothing, nor does a dot inside a name or a number.</summary>
    private static (string First, string After) FirstSentence(string text)
    {
        var (open, code, bold) = (0, false, false);
        for (var i = 0; i < text.Length; i++)
        {
            var c = text[i];
            if (c == '`') code = !code;
            if (code) continue;
            if (c == '*' && i > 0 && text[i - 1] == '*') bold = !bold;
            if ("（(「『“[".Contains(c)) open++;
            if ("）)」』”]".Contains(c)) open = Math.Max(open - 1, 0);
            if (open > 0 || bold || c is not ('。' or '.')) continue;
            var rest = text[(i + 1)..];
            if (c == '.' && rest.Length > 0 && (rest.Length < 2 || rest[0] != ' ' || char.IsLower(rest[1]))) continue;
            return (text[..i], rest.Trim());
        }
        return (text, "");
    }

    [GeneratedRegex("[A-Za-z]+")]
    private static partial Regex Word();

    /// <summary>The words that say a kind, those of older versions too; bold in some of those, with the colon or without it.</summary>
    [GeneratedRegex(@"^(?<bold>\*\*)?(?:(?<new>新功能|新增|New)|(?<improved>改进|Improved)|(?<fixed>修复|Fixed|Fix))(?:（[^）]*）| \([^)]*\))?(?(bold)(?:[：:]\*\*|\*\*[：:])|[：:])\s*")]
    private static partial Regex Start();
}
