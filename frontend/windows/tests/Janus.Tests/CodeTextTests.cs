using System.Diagnostics;
using System.Runtime.CompilerServices;
using Janus.Base;
using Janus.Markdown;

namespace Janus.Tests;

public sealed class CodeTextTests
{
    private static string Here([CallerFilePath] string path = "") => Path.GetDirectoryName(path)!;

    private static List<string> Said(string code, IEnumerable<CodeRun> runs) => [.. runs.Select(r => code.Substring(r.Start, r.Length))];

    /// <summary>The Mac app's `CodeColorsTests` read the same file.</summary>
    [Fact]
    public void Every_language_is_read_as_both_apps_agree_it_is()
    {
        var (language, place, line, read) = ((CodeLanguage?)null, (CodeLanguage.Place?)null, "", 0);
        foreach (var l in File.ReadAllText(Path.Combine(Here(), "..", "..", "..", "..", "backend", "testdata", "code_marks.txt")).Split('\n'))
        {
            if (l.StartsWith("== ", StringComparison.Ordinal))
            {
                language = CodeLanguage.Named(l[3..]);
                Assert.True(language is not null, l);
                place = language.Start;
            }
            else if (l.StartsWith("| ", StringComparison.Ordinal)) line = l[2..];
            else if (l.StartsWith('^') && place is not null)
            {
                var marks = new string(' ', line.Length).ToCharArray();
                foreach (var run in CodeLanguage.Read(line, ref place)) Array.Fill(marks, "ksc/n+-"[(int)run.Mark], run.Start, run.Length);
                Assert.True(l[Math.Min(2, l.Length)..] == new string(marks).TrimEnd(' '), $"{language!.Name}: {line}\n{new string(marks)}\n{l}");
                read++;
            }
        }
        Assert.True(read > 100);
    }

    [Theory]
    [InlineData("Python", "python")]
    [InlineData("js{1,3}", "javascript")]
    [InlineData("tsx", "javascript")]
    [InlineData("src/app.rs", "rust")]
    [InlineData("c++", "c")]
    [InlineData("C#", "csharp")]
    [InlineData("sh", "bash")]
    [InlineData("", null)]
    [InlineData("text", null)]
    [InlineData("mermaid", null)]
    [InlineData("{}", null)]
    public void A_language_is_found_by_what_stands_after_a_fence(string written, string? name) => Assert.Equal(name, CodeLanguage.Named(written)?.Name);

    [Theory]
    [InlineData("/a b/x.PY", "python")]
    [InlineData("Dockerfile", "dockerfile")]
    [InlineData("Dockerfile.dev", "dockerfile")]
    [InlineData(@"C:\x\a.cs", "csharp")]
    [InlineData(".env", "toml")]
    [InlineData("a/Makefile", "makefile")]
    [InlineData("x.test.ts", "javascript")]
    [InlineData("", null)]
    [InlineData("LICENSE", null)]
    [InlineData("a.png", null)]
    [InlineData("env.txt", null)]
    public void A_language_is_found_by_a_file(string path, string? name) => Assert.Equal(name, CodeLanguage.Of(path)?.Name);

    [Fact]
    public void A_text_that_grows_is_at_every_moment_as_it_would_be_at_once()
    {
        const string code = "def a():\r\n    '''one\n    two'''\n    return f\"{1}\"\n\n# end 👩‍👩‍👧\n";
        for (var n = 1; n <= code.Length; n++)
        {
            var now = code[..n];
            // Another one, written at the same time, does not get in its way.
            _ = CodeText.Block("x = '''" + now, "python");
            var (place, at, whole) = (CodeLanguage.Named("python")!.Start, 0, new List<CodeRun>());
            foreach (var line in now.Split('\n'))
            {
                whole.AddRange(CodeLanguage.Read(line.TrimEnd('\r'), ref place).Select(r => r with { Start = r.Start + at }));
                at += line.Length + 1;
            }
            Assert.Equal(whole, CodeText.Block(now, "python"));
        }
        Assert.Equal(["if", "1"], Said("if x: 1", CodeText.File("if x: 1", "/a/b.py")));
        Assert.Empty(CodeText.Block("if x: 1", "text"));
    }

    [Fact]
    public void Of_a_change_what_was_taken_out_goes_on_from_the_old_text_and_what_was_put_in_from_the_new()
    {
        (char, string)[] lines = [(' ', "x = 1"), ('-', "'''old"), ('+', "y = 2"), ('-', "if'''"), ('+', "if y: pass"), (' ', "if x: pass")];
        var read = CodeText.Diff(lines, "a.py");
        Assert.Equal(["if'''"], Said("if'''", read[3]));
        Assert.Equal(["if", "pass"], Said("if y: pass", read[4]));
        Assert.Equal(["if", "pass"], Said("if x: pass", read[5]));
        Assert.All(CodeText.Diff(lines, "a.bin"), Assert.Empty);
    }

    [Fact]
    public void What_is_too_long_is_not_read_one_line_and_the_end_of_a_text()
    {
        var code = "if " + string.Concat(Enumerable.Repeat("1 ", CodeLanguage.Longest)) + "\nif";
        Assert.Equal(["if"], Said(code, CodeText.Block(code, "python")));
        var many = string.Concat(Enumerable.Repeat("if 1\n", CodeText.Most / 5 + 1000)) + "if";
        Assert.Equal(CodeText.Most / 5 * 2, CodeText.Block(many, "python").Count);
    }

    /// <summary>On one line, what makes a pattern look ahead again and again: four times as long takes no more than some times as much.</summary>
    [Fact]
    public void A_line_costs_as_much_as_it_is_long()
    {
        foreach (var name in new[] { "javascript", "css", "html", "yaml", "makefile", "bash", "sql", "rust", "markdown" })
        {
            foreach (var hard in new[] { "<", "a<", "$(", "a-", "{", "\"\\", "/[", "a:", "[", " ", "`" })
            {
                var (brief, whole) = (Time(400), Time(1600));
                Assert.True(whole < Math.Max(brief * 40, 50), $"{name} {hard}: {brief} ms, then {whole} ms");

                double Time(int length)
                {
                    var line = string.Concat(Enumerable.Repeat(hard, length / hard.Length));
                    return Enumerable.Range(0, 3).Min(_ =>
                    {
                        var (place, clock) = (CodeLanguage.Named(name)!.Start, Stopwatch.StartNew());
                        CodeLanguage.Read(line, ref place);
                        return clock.Elapsed.TotalMilliseconds;
                    });
                }
            }
        }
    }
}
