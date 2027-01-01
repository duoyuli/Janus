using Janus.Base;

namespace Janus.Markdown;

/// <summary>What the code of a page is made of: of a code block, and of the lines of a change. Where no language is known, in a line too long to read and past
/// <see cref="Most"/> there is nothing to color.</summary>
public static class CodeText
{
    /// <summary>As much of one text as is read.</summary>
    public const int Most = 200_000;

    /// <summary>A code block, by what stands after its fence. One that goes on from one read before, as a reply being written does, costs its new lines only.</summary>
    public static Many<CodeRun> Block(string code, string language) => CodeLanguage.Named(language) is { } known ? Read(code, known) : [];

    /// <summary>What is in the file at <paramref name="path"/>, or the beginning of it.</summary>
    public static Many<CodeRun> File(string code, string path) => CodeLanguage.Of(path) is { } known ? Read(code, known) : [];

    /// <summary>The lines of a change to the file at <paramref name="path"/>, each by itself and without its mark (`+`, `-`, a space). Those taken out go on from the
    /// old text and those put in from the new.</summary>
    public static Many<Many<CodeRun>> Diff(IReadOnlyList<(char Mark, string Text)> lines, string path)
    {
        if (CodeLanguage.Of(path) is not { } language) return [.. lines.Select(_ => (Many<CodeRun>)[])];
        var (old, now, left) = (language.Start, language.Start, Most);
        return [.. lines.Select(line =>
        {
            left -= line.Text.Length;
            if (left <= 0) return (Many<CodeRun>)[];
            if (line.Mark == '-') return [.. CodeLanguage.Read(line.Text, ref old)];
            Many<CodeRun> runs = [.. CodeLanguage.Read(line.Text, ref now)];
            // What did not change is in both.
            if (line.Mark != '+') old = now;
            return runs;
        })];
    }

    /// <summary>The whole lines of a text that may go on, and where the next one starts.</summary>
    private sealed record Growing(CodeLanguage Language, string Done, List<CodeRun> Runs, CodeLanguage.Place Place);

    private static readonly Lock Reading = new();
    /// <summary>The few last read, the newest last: as many as are likely to be written at once.</summary>
    private static readonly List<Growing> Recent = [];

    private static Many<CodeRun> Read(string code, CodeLanguage language)
    {
        lock (Reading)
        {
            var known = Recent.Where(g => g.Language == language && code.StartsWith(g.Done, StringComparison.Ordinal)).MaxBy(g => g.Done.Length);
            var (at, runs, place) = known is null ? (0, [], language.Start) : (known.Done.Length, known.Runs, known.Place);
            // The line being written is read again each time; the ones before it are not.
            for (var end = code.IndexOf('\n', at); end >= 0; end = code.IndexOf('\n', at))
            {
                if (end < Most) Line(at, end, ref place);
                at = end + 1;
            }
            if (at > 0)
            {
                if (known is not null) Recent.Remove(known);
                Recent.Add(new(language, code[..at], runs, place));
                if (Recent.Count > 4) Recent.RemoveAt(0);
            }
            var whole = runs.Count;
            if (code.Length <= Most) Line(at, code.Length, ref place);
            Many<CodeRun> all = [.. runs];
            runs.RemoveRange(whole, runs.Count - whole);
            return all;

            void Line(int from, int to, ref CodeLanguage.Place where)
            {
                foreach (var run in CodeLanguage.Read(code[from..to].TrimEnd('\r'), ref where)) runs.Add(run with { Start = run.Start + from });
            }
        }
    }
}
