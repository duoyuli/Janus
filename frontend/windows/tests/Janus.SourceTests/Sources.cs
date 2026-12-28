using System.Runtime.CompilerServices;

namespace Janus.SourceTests;

/// <summary>The Windows app's own files, as they are in the repository.</summary>
internal static class Sources
{
    /// <summary>`frontend/windows`.</summary>
    public static string Windows { get; } = Path.GetFullPath(Path.Combine(Here(), "..", ".."));
    public static string Repository { get; } = Path.GetFullPath(Path.Combine(Windows, "..", ".."));

    private static string Here([CallerFilePath] string path = "") => Path.GetDirectoryName(path)!;

    /// <summary>Each file under <paramref name="folder"/> of `frontend/windows` that ends in <paramref name="ending"/>, what was built left out.</summary>
    public static IEnumerable<(string Name, string Text)> Files(string folder, string ending) =>
        from path in Directory.EnumerateFiles(Path.Combine(Windows, folder), "*" + ending, SearchOption.AllDirectories)
        let name = Path.GetRelativePath(Windows, path).Replace('\\', '/')
        where !name.Contains("/obj/", StringComparison.Ordinal) && !name.Contains("/bin/", StringComparison.Ordinal)
        orderby name
        select (name, File.ReadAllText(path));

    /// <summary>The lines of <paramref name="text"/> that are not a comment of their own, with their numbers.</summary>
    public static IEnumerable<(int Number, string Text)> Code(string text) =>
        text.Split('\n').Select((line, i) => (i + 1, line)).Where(l => !l.line.TrimStart().StartsWith("//", StringComparison.Ordinal));
}
