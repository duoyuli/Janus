using System.Collections.Frozen;
using System.Text.Json;
using System.Text.RegularExpressions;

namespace Janus.Markdown;

/// <summary>What a piece of code is, as far as its color goes. What it says nothing of is the text's own color. `Name` is what something is called where that
/// stands out (a function, a type, a tag, a key); the last two are lines of a diff.</summary>
public enum CodeMark { Keyword, String, Constant, Comment, Name, Added, Removed }

/// <summary>A stretch of a text that is <paramref name="Mark"/>.</summary>
public readonly record struct CodeRun(int Start, int Length, CodeMark Mark)
{
    public int End => Start + Length;
}

/// <summary>A language as `languages.json` has it, read a line at a time: what a line is depends on it and on where the one before left off (<see cref="Place"/>), so
/// what is added at the end costs its own lines only. What the file says, and what each rule means, is told with the Mac app's engine, which reads the same one
/// (`JanusDesign/CodeLanguage.swift`); `backend/testdata/code_marks.txt` keeps the two the same.</summary>
public sealed class CodeLanguage
{
    /// <summary>Where a line starts: the state it is in, the line that ends it where there is one, and what it goes back to.</summary>
    public sealed class Place
    {
        internal Place(State state, Place? around = null, string? stop = null) => (State, Around, Stop, Depth) = (state, around, stop, around is null ? 1 : around.Depth + 1);

        internal State State { get; }
        internal Place? Around { get; }
        internal string? Stop { get; }
        internal int Depth { get; }
    }

    /// <summary>A line longer than this is no code anyone reads (a bundle, a data URL), and stays as it is.</summary>
    public const int Longest = 2000;
    /// <summary>Deeper than anyone writes: what is past it is read as what it is in.</summary>
    private const int Deepest = 64;

    private readonly Written written;
    private readonly FrozenDictionary<string, CodeMark> words;
    private readonly Dictionary<string, State> states = [];

    private CodeLanguage(Written written)
    {
        this.written = written;
        Name = written.Names.Split(' ')[0];
        words = (from kind in written.Words ?? [] from word in Parts(kind.Value) select KeyValuePair.Create(word, Enum.Parse<CodeMark>(kind.Key, ignoreCase: true))).ToFrozenDictionary();
    }

    /// <summary>The first of its names.</summary>
    public string Name { get; }

    public Place Start => new(StateOf("start"));

    /// <summary>What <paramref name="line"/> is made of, in order, without what has no mark; <paramref name="place"/> is then where the next line starts.</summary>
    public static List<CodeRun> Read(string line, ref Place place)
    {
        List<CodeRun> runs = [];
        if (line.Length > Longest) return runs;
        if (place is { Stop: { } stop, Around: { } around })
        {
            Put(0, line.Length, place.State.Rest);
            if (line.Trim() == stop) place = around;
            return runs;
        }
        var at = 0;
        (State State, string Stop)? below = null;
        while (at < line.Length)
        {
            if (place.State.Match(line, at) is not var (from, length, rule))
            {
                Put(at, line.Length, place.State.Rest);
                break;
            }
            Put(at, from, place.State.Rest);
            Put(from, from + length, rule.MarkOf(line.AsSpan(from, length)));
            at = from + length;
            switch (rule.Leads)
            {
                case '-' when place.Around is { } back: place = back; break;
                case '+': if (place.Depth < Deepest) place = new(rule.To, place); break;
                case '=': place = new(rule.To, place.Around); break;
                case '~' when LastWord(line.AsSpan(from, length)) is { } word: below = (rule.To, word); break;
                case '-' or ' ' when length == 0:
                    if (rule.Leads == ' ') Put(at, at + 1, place.State.Rest);
                    at++;
                    break;
            }
        }
        if (below is var (state, end) && place.Depth < Deepest) place = new(state, place, end);
        return runs;

        void Put(int from, int to, CodeMark? mark)
        {
            if (mark is not { } known || to <= from) return;
            if (runs is [.., var last] && last.Mark == known && last.End == from) runs[^1] = last with { Length = to - last.Start };
            else runs.Add(new(from, to - from, known));
        }
    }

    private static string? LastWord(ReadOnlySpan<char> said)
    {
        var end = said.Length;
        while (end > 0 && !OfWord(said[end - 1])) end--;
        var start = end;
        while (start > 0 && OfWord(said[start - 1])) start--;
        return start == end ? null : said[start..end].ToString();

        static bool OfWord(char c) => char.IsLetterOrDigit(c) || c == '_';
    }

    // MARK: Finding one

    /// <summary>The language a code block names, by what is written after its fence (`python`, `js{1,3}`, `src/app.ts`).</summary>
    public static CodeLanguage? Named(string written)
    {
        var end = 0;
        while (end < written.Length && (char.IsLetterOrDigit(written[end]) || "+#-_./".Contains(written[end]))) end++;
        var word = written[..end];
        return end == 0 ? null : All.Value.Names.GetValueOrDefault(word.ToLowerInvariant()) ?? Of(word);
    }

    /// <summary>The language of a file, by its whole name or its extension.</summary>
    public static CodeLanguage? Of(string file)
    {
        var name = file[(file.LastIndexOfAny(['/', '\\']) + 1)..];
        var files = All.Value.Files;
        if (files.GetValueOrDefault(name) is { } whole) return whole;
        var parts = name.Split('.', StringSplitOptions.RemoveEmptyEntries);
        // `app.ts`, and what has a name before its dot: `Dockerfile.dev`.
        if (parts.Length < 2) return null;
        return files.GetValueOrDefault(parts[^1].ToLowerInvariant()) ?? (char.IsUpper(parts[0][0]) ? files.GetValueOrDefault(parts[0]) : null);
    }

    private static readonly Lazy<(Dictionary<string, CodeLanguage> Names, Dictionary<string, CodeLanguage> Files)> All = new(() =>
    {
        using var stream = typeof(CodeLanguage).Assembly.GetManifestResourceStream("languages.json")!;
        Dictionary<string, CodeLanguage> names = [], files = [];
        foreach (var written in JsonSerializer.Deserialize<Written[]>(stream, JsonSerializerOptions.Web)!)
        {
            var language = new CodeLanguage(written);
            foreach (var name in Parts(written.Names)) names[name] = language;
            foreach (var file in Parts(written.Files ?? "")) files[file] = language;
        }
        return (names, files);
    });

    private static string[] Parts(string list) => list.Split(' ', StringSplitOptions.RemoveEmptyEntries);

    // MARK: What is in the file

    private sealed record Written(string Names, string? Files, bool Fold, Dictionary<string, string>? Words, Dictionary<string, Written.State> States)
    {
        internal sealed record State(string Rest, string[][] Rules);
    }

    /// <param name="of">The language it was written for: the words it looks up, the states it leads to.</param>
    /// <param name="leads">`+`, `-`, `=` or `~`, or a space where it stays; <paramref name="to"/> is the state.</param>
    internal sealed class Rule(CodeLanguage of, string pattern, CodeMark? own, bool word, char leads, string to)
    {
        public string Pattern => pattern;
        public char Leads => leads;
        public State To => of.StateOf(to);

        public CodeMark? MarkOf(ReadOnlySpan<char> said)
        {
            if (!word) return own;
            var key = said.ToString();
            return of.words.TryGetValue(of.written.Fold ? key.ToLowerInvariant() : key, out var known) ? known : own;
        }
    }

    internal sealed class State(CodeMark? rest, List<Rule> rules)
    {
        /// <summary>All the rules in one pattern, each a group: what comes first in the line is found in one look.</summary>
        private readonly Regex? pattern = rules.Count == 0 ? null : new(string.Join('|', rules.Select(r => $"({r.Pattern})")), RegexOptions.CultureInvariant);

        public CodeMark? Rest => rest;

        public (int From, int Length, Rule Rule)? Match(string line, int from)
        {
            if (pattern?.Match(line, from) is not { Success: true } found) return null;
            for (var i = 0; i < rules.Count; i++) if (found.Groups[i + 1].Success) return (found.Index, found.Length, rules[i]);
            return null;
        }
    }

    private static readonly Lock Making = new();

    /// <summary>Made the first time a text needs it: most of them never are.</summary>
    private State StateOf(string name)
    {
        lock (Making)
        {
            if (!states.TryGetValue(name, out var made)) states[name] = made = new(MarkNamed(written.States[name].Rest), [.. RulesOf(name)]);
            return made;
        }
    }

    private static CodeMark? MarkNamed(string name) => Enum.TryParse<CodeMark>(name, ignoreCase: true, out var mark) ? mark : null;

    private IEnumerable<Rule> RulesOf(string state) => written.States[state].Rules.SelectMany(rule =>
    {
        if (rule is [var other])
        {
            var from = other[1..].Split('.');
            return from.Length == 1 ? RulesOf(from[0]) : All.Value.Names[from[0]].RulesOf(from[1]);
        }
        var mark = rule[1].Split(':');
        return [new Rule(this, rule[0], MarkNamed(mark[^1]), mark[0] == "word", rule is [_, _, { Length: > 0 } leads] ? leads[0] : ' ', rule is [_, _, { Length: > 1 } to] ? to[1..] : "")];
    });
}
