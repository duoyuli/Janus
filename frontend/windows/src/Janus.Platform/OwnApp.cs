namespace Janus.Platform;

/// <summary>
/// Which files 「用默认应用打开」 is offered for. An agent wrote them, and to Windows opening a program or a script is running it. Those that only show something are named, not those that
/// run: which run is for every program on the computer to add to (`.py` once Python is installed, `.jar` with Java).
/// </summary>
public static class OwnApp
{
    // No Office file that can hold macros (`.doc`, `.xls`, `.docm`), nor any other source code: `.js` runs.
    private static readonly HashSet<string> Shown = new(StringComparer.OrdinalIgnoreCase)
    {
        ".md", ".markdown", ".txt", ".log", ".csv", ".tsv", ".json", ".xml", ".yaml", ".yml", ".toml",
        ".pdf", ".docx", ".xlsx", ".pptx", ".odt", ".ods", ".odp", ".epub", ".html", ".htm",
        ".png", ".jpg", ".jpeg", ".gif", ".webp", ".bmp", ".tif", ".tiff", ".heic", ".svg",
        ".mp3", ".m4a", ".wav", ".mp4", ".mov", ".webm",
    };

    /// <summary>Whether the file at <paramref name="path"/> only shows something. One on another machine is not opened either: asking for it tells that machine who the person is.</summary>
    public static bool Opens(string path)
    {
        if (path.Length < 3 || path[0] is '\\' or '/' && path[1] is '\\' or '/' or '?') return false;
        var name = path[(path.LastIndexOfAny(['\\', '/']) + 1)..];
        // `a.exe:b.pdf` is a stream of a program.
        return !name.Contains(':', StringComparison.Ordinal) && Shown.Contains(Path.GetExtension(name));
    }
}
