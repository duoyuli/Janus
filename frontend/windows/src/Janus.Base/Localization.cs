using System.Collections.Frozen;
using System.Globalization;
using System.Runtime.CompilerServices;
using System.Text;
using System.Text.RegularExpressions;

namespace Janus.Base;

public enum AppLanguage { System, Chinese, English }

/// <summary>The words of the interface. The code writes them in Chinese; the English is the one table both apps
/// read (<c>frontend/macos/Sources/JanusBase/en.lproj/Localizable.strings</c>), whose keys have
/// <c>%@</c> where the code puts a text and <c>%lld</c> where it puts a whole number.</summary>
public static partial class L
{
    private static readonly Lazy<FrozenDictionary<string, string>> English = new(() =>
    {
        using var stream = typeof(L).Assembly.GetManifestResourceStream("en.strings")
            ?? throw new InvalidOperationException("the English words are not in Janus.Base");
        using var reader = new StreamReader(stream);
        return Table(reader.ReadToEnd());
    });

    /// <summary>`"key" = "words";` lines, as Apple writes them; the last of a key counts. Swift writes a whole number by its size (`%d`,
    /// `%lld`); here every one is `%lld`.</summary>
    internal static FrozenDictionary<string, string> Table(string strings)
    {
        var table = new Dictionary<string, string>();
        foreach (Match m in Entry().Matches(strings)) table[Number().Replace(Unescaped(m.Groups[1].Value), "%$1lld")] = Unescaped(m.Groups[2].Value);
        return table.ToFrozenDictionary();
    }

    [GeneratedRegex("""^"((?:[^"\\]|\\.)*)"\s*=\s*"((?:[^"\\]|\\.)*)"\s*;""", RegexOptions.Multiline | RegexOptions.CultureInvariant)]
    private static partial Regex Entry();

    [GeneratedRegex(@"(?<!%)%(\d+\$)?l?d")]
    private static partial Regex Number();

    private static string Unescaped(string s) => Escape().Replace(s, m => m.Value[1] switch
    {
        'n' => "\n",
        't' => "\t",
        'r' => "\r",
        'U' or 'u' when m.Length == 6 => ((char)int.Parse(m.ValueSpan[2..], NumberStyles.HexNumber, CultureInfo.InvariantCulture)).ToString(),
        var c => c.ToString(),
    });

    [GeneratedRegex("""\\(?:[Uu][0-9A-Fa-f]{4}|.)""", RegexOptions.Singleline)]
    private static partial Regex Escape();

    /// <summary>What the person chose (`LanguageSettings`), read by every word drawn.</summary>
    private static bool InEnglish => LanguageSettings.Shared.InEnglish;

    /// <summary>The language as the server names it (`lang`): what it writes every view and tells agents in.</summary>
    public static string ServerLanguage => InEnglish ? "en" : "zh";

    public static CultureInfo Culture => CultureInfo.GetCultureInfo(InEnglish ? "en-US" : "zh-CN");

    /// <summary><paramref name="chinese"/> in the app's language.</summary>
    public static string Text(string chinese) => InEnglish ? Words(chinese, chinese) : chinese;

    /// <summary>The same for words with values in them: <c>L.Text($"已删除 {name}")</c>. Before the other: where every value is a constant the compiler makes one text of it, which is no key.</summary>
    [OverloadResolutionPriority(1)]
    public static string Text(Phrase phrase) => phrase.Written(InEnglish);

    /// <summary>A word whose Chinese another concept shares but whose English it does not, looked up by
    /// <paramref name="key"/>.</summary>
    public static string Keyed(string key, string chinese) => InEnglish ? Words(key, chinese) : chinese;

    /// <summary>A label the service's catalogs give in Chinese, as it is where the table has none for it.</summary>
    public static string CatalogText(string chinese) => Text(chinese);

    private static string Words(string key, string otherwise) => English.Value.GetValueOrDefault(key, otherwise);

    /// <summary>Whether the table has English for <paramref name="key"/>.</summary>
    public static bool Has(string key) => English.Value.ContainsKey(key);

    /// <summary>Words with values in them, as `$"…"` hands them over: the key of the table, and the values.</summary>
    [InterpolatedStringHandler]
    public ref struct Phrase
    {
        private readonly StringBuilder key;
        private readonly List<string> values;

        public Phrase(int literalLength, int formattedCount)
        {
            key = new(literalLength + formattedCount * 4);
            values = new(formattedCount);
        }

        public readonly void AppendLiteral(string s) => key.Append(s.Replace("%", "%%", StringComparison.Ordinal));

        public readonly void AppendFormatted(string? s) => Append("%@", s ?? "");
        public readonly void AppendFormatted(int n) => Append("%lld", n.ToString(CultureInfo.InvariantCulture));
        public readonly void AppendFormatted(long n) => Append("%lld", n.ToString(CultureInfo.InvariantCulture));

        private readonly void Append(string specifier, string value)
        {
            key.Append(specifier);
            values.Add(value);
        }

        /// <summary>The key of the table, for the test that every one has its English.</summary>
        public readonly string Key => key.ToString();

        internal readonly string Written(bool english)
        {
            var format = Key;
            return english ? Fill(Words(format, format), values) : Spaced(format, values);
        }
    }

    /// <summary><paramref name="format"/> with each `%@` and `%lld` replaced by the next value, or by the one its number
    /// names (`%2$@`), and `%%` by a percent sign.</summary>
    internal static string Fill(string format, IReadOnlyList<string> values)
    {
        var next = 0;
        return Specifier().Replace(format, m =>
        {
            if (m.Value == "%%") return "%";
            var at = m.Groups[1].Success ? int.Parse(m.Groups[1].ValueSpan, CultureInfo.InvariantCulture) - 1 : next++;
            return at < values.Count ? values[at] : "";
        });
    }

    /// <summary>The Chinese <paramref name="format"/> with its values in, a text among them set as the service sets its own (`joined_zh` in
    /// `backend/crates/janus-base/src/text.rs`): a space where a name in Latin letters or digits meets a Chinese character, none between two Chinese
    /// ones, whatever the code wrote. A path keeps the space written beside it, which shows where it ends.</summary>
    internal static string Spaced(string format, IReadOnlyList<string> values)
    {
        var said = new StringBuilder();
        // Where the text before ended, while nothing came after it but one space: two values set apart stay so.
        var (next, at, ended, path) = (0, 0, -1, false);
        void Put(string words)
        {
            if (words.Length == 0) return;
            if (ended == said.Length && said.Length > 0)
            {
                if (Apart(said[^1], words[0])) said.Append(' ');
                else if (!path && words is [' ', var then, ..] && Han(said[^1]) && Han(then)) words = words[1..];
            }
            said.Append(words);
            if (words != " ") ended = -1;
        }
        foreach (Match m in Specifier().Matches(format))
        {
            Put(format[at..m.Index]);
            at = m.Index + m.Length;
            if (m.Value == "%%") { Put("%"); continue; }
            var value = next < values.Count ? values[next++] : "";
            if (!m.Value.EndsWith('@')) { Put(value); continue; }
            if (value.Length == 0) continue;
            path = value.AsSpan().ContainsAny('/', '\\');
            if (said.Length > 0 && Apart(said[^1], value[0])) said.Append(' ');
            else if (!path && ended < 0 && said.Length > 1 && said[^1] == ' ' && Han(said[^2]) && Han(value[0])) said.Length--;
            said.Append(value);
            ended = said.Length;
        }
        Put(format[at..]);
        return said.ToString();
    }

    private static bool Han(char c) => c is >= '\u4e00' and <= '\u9fff';

    private static bool Apart(char a, char b) => Han(a) && char.IsAsciiLetterOrDigit(b) || char.IsAsciiLetterOrDigit(a) && Han(b);

    [GeneratedRegex(@"%%|%(?:(\d+)\$)?(?:@|lld|ld|d)")]
    private static partial Regex Specifier();
}

/// <summary>The language the person chose, kept in the app's settings. With <see cref="L"/> the one thing of the app
/// that is one for the process: every word drawn reads it.</summary>
public sealed class LanguageSettings
{
    private const string Key = "janus.language";
    public static LanguageSettings Shared { get; } = new();

    private Defaults? defaults;
    private AppLanguage selection;

    /// <summary>The composition root says where the choice is kept, before the first window.</summary>
    public void Keep(Defaults kept)
    {
        defaults = kept;
        selection = kept.String(Key) switch { "zh-Hans" => AppLanguage.Chinese, "en" => AppLanguage.English, _ => AppLanguage.System };
        Settle();
    }

    public AppLanguage Selection
    {
        get => selection;
        set
        {
            selection = value;
            defaults?.Set(Key, value switch { AppLanguage.Chinese => "zh-Hans", AppLanguage.English => "en", _ => "system" });
            Settle();
        }
    }

    /// <summary>Following the system, Chinese for a Chinese Windows and English for every other.</summary>
    internal bool InEnglish { get; private set; }

    private void Settle() => InEnglish = selection switch
    {
        AppLanguage.English => true,
        AppLanguage.Chinese => false,
        _ => !CultureInfo.CurrentUICulture.TwoLetterISOLanguageName.Equals("zh", StringComparison.OrdinalIgnoreCase),
    };
}
