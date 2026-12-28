namespace Janus.Platform;

/// <summary>
/// Which files open in the app Windows has for them: by a click on a link (<see cref="OpensLinked"/>), or when the person picks 「用默认应用打开」 (<see cref="Opens"/>). An agent wrote both the
/// file and the link, and to Windows opening a program or a script is running it. Those that only show something are named, not those that run: which run is for every program on the
/// computer to add to (`.py` once Python is installed, `.jar` with Java).
/// </summary>
public static class OwnApp
{
    // A click on a link says less of what comes than the menu does: no page (`.html`, `.svg`), whose scripts a browser runs.
    private static readonly HashSet<string> Linked = new(StringComparer.OrdinalIgnoreCase) { ".pdf", ".png", ".jpg", ".jpeg", ".gif", ".webp", ".bmp", ".tif", ".tiff", ".heic" };

    // No Office file that can hold macros (`.doc`, `.xls`, `.docm`), nor any other source code: `.js` runs.
    private static readonly HashSet<string> Shown = new(Linked, StringComparer.OrdinalIgnoreCase)
    {
        ".md", ".markdown", ".txt", ".log", ".csv", ".tsv", ".json", ".xml", ".yaml", ".yml", ".toml",
        ".docx", ".xlsx", ".pptx", ".odt", ".ods", ".odp", ".epub", ".html", ".htm",
        ".svg", ".mp3", ".m4a", ".wav", ".mp4", ".mov", ".webm",
    };

    /// <summary>Whether the file at <paramref name="path"/> only shows something. One on another machine is not opened either: asking for it tells that machine who the person is.</summary>
    public static bool Opens(string path) => IsOf(Shown, path);

    /// <summary>Whether a click on a link to it opens it: a PDF or a picture. Any other is shown in its folder.</summary>
    public static bool OpensLinked(string path) => IsOf(Linked, path);

    private static bool IsOf(HashSet<string> kinds, string path)
    {
        if (path.Length < 3 || path[0] is '\\' or '/' && path[1] is '\\' or '/' or '?') return false;
        var name = path[(path.LastIndexOfAny(['\\', '/']) + 1)..];
        // `a.exe:b.pdf` is a stream of a program.
        return !name.Contains(':', StringComparison.Ordinal) && kinds.Contains(Path.GetExtension(name));
    }
}
