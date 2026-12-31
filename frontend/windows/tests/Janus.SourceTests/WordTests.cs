using System.Text;
using System.Text.RegularExpressions;
using Janus.Base;

namespace Janus.SourceTests;

/// <summary>The words the app shows, in both languages. The English is the Mac app's own file: one place for both.</summary>
public sealed partial class WordTests
{
    [Fact]
    public void Every_word_shown_has_its_english()
    {
        var table = L.Table(File.ReadAllText(Path.Combine(Sources.Repository, "frontend/macos/Sources/JanusBase/en.lproj/Localizable.strings"))).Keys.Select(Shape).ToHashSet();
        var missing = from file in Sources.Files("src", ".cs")
                      from word in Words(file.Text)
                      where !table.Contains(Shape(word))
                      select $"{file.Name}: {word}";
        Assert.Empty(missing.Distinct());
    }

    /// <summary>The table is the Mac app's: what names a Mac there needs words of its own here.</summary>
    [Fact]
    public void No_word_shown_names_a_mac()
    {
        var table = L.Table(File.ReadAllText(Path.Combine(Sources.Repository, "frontend/macos/Sources/JanusBase/en.lproj/Localizable.strings")))
            .GroupBy(pair => Shape(pair.Key)).ToDictionary(same => same.Key, same => string.Join("\n", same.Select(pair => pair.Value)));
        var named = from file in Sources.Files("src", ".cs")
                    from word in Words(file.Text)
                    let said = $"{word} = {table.GetValueOrDefault(Shape(word))}"
                    where OfAMac().IsMatch(said)
                    select $"{file.Name}: {said}";
        Assert.Empty(named.Distinct());
        Assert.Matches(OfAMac(), "在这台 Mac 上");
        Assert.DoesNotMatch(OfAMac(), "Machine");
    }

    [GeneratedRegex(@"(?<![A-Za-z0-9])(?:Mac|Finder|Trash)(?![A-Za-z0-9])|macOS|访达|钥匙串|系统设置|System Settings|废纸篓|[Kk]eychain|⌘|⌥")]
    private static partial Regex OfAMac();

    /// <summary>Punctuation between values is words too: 「甲：乙」 is "A: B" in English.</summary>
    [Fact]
    public void Punctuation_between_values_is_translated() =>
        Assert.Empty(from file in Sources.Files("src", ".cs")
                     from line in Sources.Code(file.Text)
                     where Untranslated().IsMatch(line.Text)
                     select $"{file.Name}:{line.Number} {line.Text.Trim()}");

    [GeneratedRegex("""(?<!L\.Text\()\$"(?:[^"{]|\{[^}"]*\})*[：，；。]""")]
    private static partial Regex Untranslated();

    [Theory]
    [InlineData("""$"{label}：{shown}" """, true)]
    [InlineData("""$"{Clock(at)} · {name}：{line}" """, true)]
    [InlineData("""L.Text($"{label}：{shown}")""", false)]
    [InlineData("""$"{Clock(at)} · {L.Text($"{name}：{line}")}" """, false)]
    public void Only_punctuation_outside_the_table_counts(string line, bool counts) => Assert.Equal(counts, Untranslated().IsMatch(line));

    /// <summary>「林一开始」 and 「Codex 开始」 come of one sentence only where something looks at the name: `L.Text` does, a C# string does not. A
    /// sentence the app puts a value in goes through it, whatever is written beside the value.</summary>
    [Fact]
    public void A_value_in_a_chinese_sentence_is_put_in_by_the_table() =>
        Assert.Empty(from file in Sources.Files("src", ".cs")
                     from line in Sources.Code(file.Text)
                     where SetByHand(line.Text)
                     select $"{file.Name}:{line.Number} {line.Text.Trim()}");

    [Theory]
    [InlineData("""$"{who} 开始" """, true)]
    [InlineData("""Say($"发给{names["a"]}")""", true)]
    [InlineData("""$"在 {L.Text($"{x}打开")} 里" """, true)]
    [InlineData("""L.Text($"{who["name"]} 开始 {id} 了")""", false)]
    [InlineData("""$"{Clock(at)} · {L.Text($"打开 {name}")}" """, false)]
    [InlineData("""$"「{name}」不在了" """, false)]
    [InlineData("""$"{who} starts" """, false)]
    [InlineData("""$"{L.Text("停止")} {item.Title}" """, true)]
    [InlineData("""$"{words} {item.Title}" """, true)]
    [InlineData("""L.Text($"{words}「{item.Title}」")""", false)]
    [InlineData("""$"{id} {task.Title}" """, false)]
    [InlineData("""$"{L.Text("值")} {i + 1}" """, false)]
    public void Only_a_value_set_by_hand_counts(string line, bool counts) => Assert.Equal(counts, SetByHand(line));

    private static bool SetByHand(string line)
    {
        for (var at = line.IndexOf("$\"", StringComparison.Ordinal); at >= 0; at = line.IndexOf("$\"", at + 1, StringComparison.Ordinal))
        {
            // A pattern may end in 「$"」, which opens nothing.
            if (at > 0 && line[at - 1] is not (' ' or '(' or '[' or '{')) continue;
            var i = at + 1;
            if (!line[..at].EndsWith("L.Text(", StringComparison.Ordinal) && BesideChinese().IsMatch(Literal(line, ref i, true))) return true;
        }
        return WordsThenValue().IsMatch(line);
    }

    [GeneratedRegex(@"[\u4e00-\u9fff] ?%@|%@ ?[\u4e00-\u9fff]")]
    private static partial Regex BesideChinese();

    /// <summary>The words of a button and what it is for, one space apart: 「停止 修正合计」. `L.Text($"{words}「{name}」")` says that.</summary>
    [GeneratedRegex("""\$"\{(?:words|label|turn|\(?[^"{}]*L\.Text\("[^"]*"\)[^"{}]*(?:"[^"]*"[^"{}]*)?)\} \{(?!i \+ 1\})""")]
    private static partial Regex WordsThenValue();

    [Fact]
    public void A_word_is_read_as_the_compiler_reads_it()
    {
        Assert.Equal(["重试", "已选 %@ 个", "用「%@」\n打开 100%%"], Words("""L.Text("重试"), L.Text($"已选 {(a ? "x" : F(b[0]))} 个") + L.Text($"用「{Name("}")}」\n打开 100%") L.Text(word)"""));
    }

    /// <summary>`%@`, `%lld` and `%1$@` are one place for a value: which it is, only the compiler knows.</summary>
    private static string Shape(string key) => Place().Replace(key, "%@");

    [GeneratedRegex(@"%(?:\d+\$)?(?:lld|ld|d|@|\.\d+f|f)")]
    private static partial Regex Place();

    /// <summary>The key of each `L.Text("…")` and `L.Text($"…")` in <paramref name="code"/>.</summary>
    private static IEnumerable<string> Words(string code)
    {
        const string call = "L.Text(";
        for (var at = code.IndexOf(call, StringComparison.Ordinal); at >= 0; at = code.IndexOf(call, at + 1, StringComparison.Ordinal))
        {
            var i = at + call.Length;
            var filled = code[i] == '$';
            if (filled) i++;
            if (code[i] == '"') yield return Literal(code, ref i, filled);
        }
    }

    /// <summary>The literal that starts at <paramref name="i"/>, each hole of it as `%@`.</summary>
    private static string Literal(string code, ref int i, bool filled)
    {
        var key = new StringBuilder();
        for (i++; code[i] != '"'; i++)
        {
            if (code[i] == '\\')
            {
                i++;
                key.Append(code[i] switch { 'n' => '\n', 't' => '\t', var c => c });
            }
            else if (filled && code[i] is '{' or '}' && code[i + 1] == code[i]) key.Append(code[i++]);
            else if (filled && code[i] == '{')
            {
                var depth = 1;
                while (depth > 0)
                {
                    i++;
                    if (code[i] == '"') Literal(code, ref i, code[i - 1] == '$');
                    else depth += code[i] switch { '{' => 1, '}' => -1, _ => 0 };
                }
                key.Append("%@");
            }
            else if (filled && code[i] == '%') key.Append("%%");
            else key.Append(code[i]);
        }
        return key.ToString();
    }
}
