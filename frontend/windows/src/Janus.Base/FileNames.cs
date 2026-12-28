namespace Janus.Base;

public static class FileNames
{
    private static readonly HashSet<string> Taken = new(["CON", "PRN", "AUX", "NUL", .. Enumerable.Range(0, 10).SelectMany(n => new[] { $"COM{n}", $"LPT{n}" })], StringComparer.OrdinalIgnoreCase);

    /// <summary><paramref name="name"/> as Windows lets a file or a folder be called: without what a path is made of, a dot or a space at its end, or a device's name. One without any of that stays as
    /// it is.</summary>
    public static string Safe(string name)
    {
        var said = string.Concat(name.Select(c => c < ' ' || "<>:\"/\\|?*".Contains(c, StringComparison.Ordinal) ? '_' : c)).Trim().TrimEnd('.', ' ');
        return said.Length == 0 || Taken.Contains(said.Split('.')[0].TrimEnd()) ? "_" + said : said;
    }
}
