namespace Janus.Base;

/// <summary>What the app itself remembers on this computer (how the sidebar is kept, the language, which key sends), in one file
/// of Janus home. The service never reads it; a file that is not there or cannot be read is as if nothing was kept.</summary>
public sealed class Defaults
{
    private readonly string? path;
    private Json kept = Json.Of();

    /// <summary>Kept in <paramref name="path"/>; with none, only for as long as the app runs.</summary>
    public Defaults(string? path = null)
    {
        this.path = path;
        if (path is null || !File.Exists(path)) return;
        try
        {
            kept = Json.Parse(File.ReadAllBytes(path));
        }
        catch (Exception e) when (e is IOException or UnauthorizedAccessException or System.Text.Json.JsonException)
        {
            // As if nothing was kept: the next change writes it anew.
        }
    }

    public Json this[string key] => kept[key];
    public string? String(string key) => kept[key].String;
    public bool Bool(string key) => kept[key].Truthy;
    public double? Double(string key) => kept[key].Double;
    public IReadOnlyList<string> Strings(string key) => kept[key].Strings;

    public void Set(string key, Json value)
    {
        if (kept[key] == value) return;
        kept = kept.With(key, value);
        if (path is null) return;
        try
        {
            Directory.CreateDirectory(Path.GetDirectoryName(path)!);
            // Whole or not at all: a file half written when the computer goes off would lose the rest.
            var next = path + ".new";
            File.WriteAllBytes(next, kept.Utf8(pretty: true));
            File.Move(next, path, overwrite: true);
        }
        catch (Exception e) when (e is IOException or UnauthorizedAccessException)
        {
            // Kept for as long as the app runs; how the sidebar was left is not worth a message.
        }
    }
}
