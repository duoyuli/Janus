using System.Text;
using System.Text.RegularExpressions;
using Janus.Base;

namespace Janus.SourceTests;

/// <summary>The words the app shows, in both languages. The English is the Mac app's own file: one place for both
/// (docs/architecture/20261227-windows_app.md#layers).</summary>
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
