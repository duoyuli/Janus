using System.Text;
using System.Text.RegularExpressions;

namespace Janus.Base;

/// <summary>The marks of the Agents' kinds, from the Mac app's own files (`frontend/macos/Sources/JanusDesign/AgentLogos`, whose origins `AgentLogo.swift` says): their
/// owners' marks, used only to say which Agent it is.</summary>
public static partial class AgentMarks
{
    /// <summary>One shape of a mark, on a square of 24: <paramref name="Data"/> as XAML writes a geometry, and its own color, null for the text's.</summary>
    public sealed record Shape(string Data, string? Color);

    /// <summary>The mark of <paramref name="kind"/> as shapes; none for a kind drawn as a picture (<see cref="Picture"/>) or without a mark.</summary>
    public static Many<Shape> Shapes(string kind)
    {
        using var stream = typeof(AgentMarks).Assembly.GetManifestResourceStream($"mark.{kind}.svg");
        if (stream is null) return [];
        using var reader = new StreamReader(stream);
        return [.. Read(reader.ReadToEnd())];
    }

    /// <summary>The mark of <paramref name="kind"/> as a PNG, for one that is no line drawing.</summary>
    public static Stream? Picture(string kind) => typeof(AgentMarks).Assembly.GetManifestResourceStream($"mark.{kind}.png");

    internal static IEnumerable<Shape> Read(string svg)
    {
        var evenOdd = svg.Contains("fill-rule=\"evenodd\"", StringComparison.Ordinal);
        foreach (Match path in Path().Matches(svg))
        {
            var fill = Fill().Match(path.Value);
            yield return new((evenOdd ? "F0 " : "F1 ") + Spaced(Data().Match(path.Value).Groups[1].Value), fill.Success ? fill.Groups[1].Value : null);
        }
    }

    /// <summary>The same path with every number apart. SVG lets numbers touch where they can still be told apart, an arc's two flags even (`01-.104`), which XAML does not
    /// read.</summary>
    internal static string Spaced(string data)
    {
        var spaced = new StringBuilder(data.Length * 2);
        var (arc, nth) = (false, 0);
        for (var i = 0; i < data.Length;)
        {
            var c = data[i];
            if (char.IsAsciiLetter(c))
            {
                spaced.Append(c).Append(' ');
                (arc, nth) = (c is 'a' or 'A', 0);
                i++;
            }
            else if (c is ' ' or ',' or '\n') i++;
            else
            {
                // The fourth and the fifth of an arc's seven are 0 or 1.
                var length = arc && nth % 7 is 3 or 4 ? 1 : Number().Match(data, i).Length;
                spaced.Append(data, i, length).Append(' ');
                i += length;
                nth++;
            }
        }
        return spaced.ToString().TrimEnd();
    }

    [GeneratedRegex("<path[^>]*>")]
    private static partial Regex Path();
    [GeneratedRegex("\\sd=\"([^\"]*)\"")]
    private static partial Regex Data();
    [GeneratedRegex("\\sfill=\"([^\"]*)\"")]
    private static partial Regex Fill();
    [GeneratedRegex(@"\G[-+]?(?:\d+\.?\d*|\.\d+)(?:[eE][-+]?\d+)?")]
    private static partial Regex Number();
}
