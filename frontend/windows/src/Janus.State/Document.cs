using System.Text;
using Janus.Base;
using Janus.Platform;
using Janus.Wire;

namespace Janus.State;

/// <summary>Where a document is read: a record's own (`GET {record}/doc`), or what one of them links to (`doc/asset`, <paramref name="By"/> the document with the link), which
/// the service lets through only for a link that is there.</summary>
public sealed record DocSource(Api? Api, string Record, string? By = null)
{
    /// <summary>The files of this computer the person picks themselves, read by the app. Pictures are not looked for: what is written in a file is no pick of the person's.</summary>
    public static readonly DocSource Local = new(null, "");

    private string At(string path) => By is null ? $"{Record}/doc?path={Api.Q(path)}" : $"{Record}/doc/asset?doc={Api.Q(By)}&path={Api.Q(path)}";

    public async Task<string> Text(string path) => Api is null ? await File.ReadAllTextAsync(path) : Encoding.UTF8.GetString(await Api.Data(At(path)));

    /// <summary>A picture document <paramref name="doc"/> shows; null when it cannot be read.</summary>
    public async Task<byte[]?> Picture(string doc, string path)
    {
        if (Api is null) return null;
        try { return await Api.Data((this with { By = doc }).At(path)); }
        catch (ApiException) { return null; }
    }
}

public sealed partial class AppStore
{
    /// <summary>The person picked files to read: the page opens each in its window.</summary>
    public event Action<IReadOnlyList<string>>? DocumentsPicked;

    /// <summary>打开 Markdown 文件…</summary>
    public async Task PickDocuments()
    {
        if (await Services.Effects.PickFiles([".md", ".markdown", ".txt"]) is { Count: > 0 } picked) DocumentsPicked?.Invoke(picked);
    }

    /// <summary>Go to the file at <paramref name="path"/>, which an agent linked to: a PDF or a picture opens in its app, any other is shown in its folder. What to tell the person
    /// where the click did not come to that; null where it did.</summary>
    public string? GoToFile(string path)
    {
        if (!Path.Exists(path)) return Gone(path);
        if (OwnApp.OpensLinked(path) && File.Exists(path)) return OpenFile(path);
        Services.Effects.Reveal(path);
        return null;
    }

    public static string Gone(string path) => L.Text($"找不到「{Path.GetFileName(path)}」，它可能被移走或删除了。");

    /// <summary>Open the file at <paramref name="path"/> in its app. Where it does not open, it is shown in its folder, and what to tell the person is returned.</summary>
    public string? OpenFile(string path)
    {
        if (Services.Effects.OpenFile(path)) return null;
        Services.Effects.Reveal(path);
        return L.Text($"没能打开「{Path.GetFileName(path)}」，已在文件资源管理器中显示。");
    }
}

/// <summary>Where a link in a document leads.</summary>
public abstract partial record DocLink
{
    [System.Text.RegularExpressions.GeneratedRegex(@"(?<=[./\\][^:]*)(:\d+){1,2}$")]
    private static partial System.Text.RegularExpressions.Regex LineIn();

    /// <summary>A heading of the same document, as the link names it.</summary>
    public sealed record Heading(string Name) : DocLink;
    /// <summary>Another Markdown file, read through this one.</summary>
    public sealed record Doc(string Path) : DocLink;
    /// <summary>A file of another kind, or a folder: where it goes is <see cref="AppStore.GoToFile"/>'s to say, as an agent wrote the link.</summary>
    public sealed record File(string Path) : DocLink;

    /// <summary>What <paramref name="target"/>, as written in document <paramref name="doc"/>, leads to; null for what is not gone to. A path on another machine is none:
    /// only looking for it would tell that machine who the person is.</summary>
    public static DocLink? Of(string doc, string target)
    {
        var cut = target.IndexOf('#', StringComparison.Ordinal);
        var (written, heading) = cut < 0 ? (target, "") : (target[..cut], Uri.UnescapeDataString(target[(cut + 1)..]));
        if (written.Length == 0) return heading.Length > 0 ? new Heading(heading) : null;
        string path;
        if (written.StartsWith("file:", StringComparison.OrdinalIgnoreCase))
        {
            if (!Uri.TryCreate(written, UriKind.Absolute, out var file) || file.IsUnc || file.Host.Length > 0) return null;
            path = file.LocalPath;
        }
        else
        {
            // Without the line in it, as agents write it: no name here holds a colon.
            path = LineIn().Replace(Uri.UnescapeDataString(written.Split('?')[0]), "");
            if (path.IndexOf(':', StringComparison.Ordinal) > 1) return null;
            if (path.StartsWith("~/", StringComparison.Ordinal) || path.StartsWith("~\\", StringComparison.Ordinal))
                path = System.IO.Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.UserProfile), path[2..]);
        }
        // `\\server`, `//server`, `\??\UNC\server`: more than one way to say another machine.
        if (path.Length == 0 || path.Contains('\0', StringComparison.Ordinal) || path.Length > 1 && path[0] is '/' or '\\' && path[1] is '/' or '\\' or '?') return null;
        doc = System.IO.Path.GetFullPath(doc);
        var whole = System.IO.Path.GetFullPath(System.IO.Path.Combine(System.IO.Path.GetDirectoryName(doc) ?? "", path));
        return heading.Length > 0 && whole.Equals(doc, StringComparison.OrdinalIgnoreCase) ? new Heading(heading) : IsMarkdown(whole) ? new Doc(whole) : new File(whole);
    }

    /// <summary><paramref name="path"/>, seen from <paramref name="folder"/>, as the link to it that <see cref="Of"/> reads: a name can hold `#` and `%`. Null for what is no path.</summary>
    public static string? To(string folder, string path) => Uri.TryCreate(System.IO.Path.Combine(folder, path), UriKind.Absolute, out var file) ? file.AbsoluteUri : null;

    public static bool IsMarkdown(string path) => System.IO.Path.GetExtension(path).ToLowerInvariant() is ".md" or ".markdown";
}

/// <summary>A document in its window: what it says, read again when the person asks, as its agent may still be writing it.</summary>
public sealed class Document(AppStore root, DocSource source, string path) : Observable
{
    private readonly ReadOrder order = new();

    public AppStore Root { get; } = root;
    public DocSource Source { get; } = source;
    public string Path { get; } = path;
    public bool Markdown { get; } = DocLink.IsMarkdown(path);

    public Loadable<string> Text { get; private set => Set(ref field, value); } = new Loadable<string>.Loading();

    /// <summary>As it is written rather than as it reads.</summary>
    public bool Raw { get; set => Set(ref field, value); }

    public async Task Load()
    {
        var n = order.Begin("text");
        Loadable<string> read;
        try { read = new Loadable<string>.Loaded(await Source.Text(Path)); }
        catch (Exception e) when (e is FileNotFoundException or DirectoryNotFoundException) { read = new Loadable<string>.Failed(new(AppStore.Gone(Path), "", e.Message) { Owner = Problem.Party.User, Context = L.Text("读取文件失败") }); }
        catch (Exception e) when (e is ApiException or IOException or UnauthorizedAccessException) { read = new Loadable<string>.Failed(Problem.Of(e) with { Context = L.Text("读取文件失败") }); }
        if (order.Land("text", n)) Text = read;
    }
}
