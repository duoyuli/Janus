namespace Janus.Platform;

/// <summary>A diagram as a picture, and how large it is in the page.</summary>
public sealed record DiagramPicture(byte[] Png, double Width, double Height);

/// <summary>The service's page that draws diagrams, open where nobody sees it.</summary>
public interface IDiagramPage : IDisposable
{
    /// <summary>The picture of <paramref name="source"/>; null where it cannot be read or is too large.</summary>
    Task<DiagramPicture?> Draw(string source, bool dark);
    /// <summary>What it runs in ended.</summary>
    bool Gone { get; }
}

/// <summary>
/// Draws the Mermaid an agent wrote, as pictures: with the service's page (`GET /api/diagram-page`), opened by <paramref name="open"/> when there is something
/// to draw and closed when there is not. One at a time. Used from the thread of the pages alone.
/// </summary>
// @project-doc docs/decisions/20270101-diagrams.md#hidden_web_view
public sealed class Diagrams(Func<string, Task<IDiagramPage?>> open)
{
    /// <summary>What is longer is no diagram anyone reads, and stays as it is written.</summary>
    public const int Longest = 20_000;
    private const int MostKept = 100;
    private const int MostBytes = 32 << 20;

    private readonly SemaphoreSlim turn = new(1);
    /// <summary>What was drawn, the oldest first; null for what cannot be: it is not tried again.</summary>
    private readonly List<(string Key, DiagramPicture? Picture)> kept = [];
    /// <summary>What went wrong once without a word that it cannot be drawn, as with the computer asleep meanwhile or the web view ended: tried once more, the next time it is looked
    /// at.</summary>
    private readonly HashSet<string> failed = [];
    private IDiagramPage? page;
    private CancellationTokenSource? resting;

    public TimeSpan Patience { get; init; } = TimeSpan.FromSeconds(10);
    public TimeSpan Idle { get; init; } = TimeSpan.FromSeconds(30);

    /// <summary>Where the page comes from: the service the app is at.</summary>
    public Func<Task<string?>>? Reads { get; set; }

    /// <summary>The picture, if it was drawn before.</summary>
    public DiagramPicture? Drawn(string source, bool dark) => Known(Key(source, dark)).Picture;

    /// <summary>The picture of <paramref name="source"/>; null where there is none to be had, or once nobody looks at it any more (<paramref name="stop"/>).</summary>
    public async Task<DiagramPicture?> Draw(string source, bool dark, CancellationToken stop = default)
    {
        var key = Key(source, dark);
        if (Known(key) is (true, var known)) return known;
        if (source.Length > Longest || string.IsNullOrWhiteSpace(source)) return null;
        try { await turn.WaitAsync(stop); }
        catch (OperationCanceledException) { return null; }
        try
        {
            if (Known(key) is (true, var meanwhile)) return meanwhile;
            // Its turn may come in the moment it is let go of.
            if (stop.IsCancellationRequested) return null;
            resting?.Cancel();
            if (page is { Gone: true }) Close();
            // Without the page, as while the service starts, it is asked for again the next time.
            if (page is null && (await Tried(() => Reads?.Invoke() ?? Task.FromResult<string?>(null)) is not { Length: > 0 } html || (page = await Opened(html)) is null)) return null;
            var said = false;
            var drawing = Tried(async () =>
            {
                var drawn = await page!.Draw(source, dark);
                said = true;
                return drawn;
            });
            var inTime = await Task.WhenAny(drawing, Task.Delay(Patience, CancellationToken.None)) == drawing;
            var picture = inTime ? await drawing : null;
            // Too slow, or its process is gone: the next one starts anew.
            var well = inTime && said && !page!.Gone;
            if (!inTime || page!.Gone) Close();
            if (well || picture is not null || !failed.Add(key)) Keep(key, picture);
            return picture;
        }
        finally
        {
            _ = Rest(resting = new());
            turn.Release();
        }
    }

    private static string Key(string source, bool dark) => (dark ? "dark|" : "light|") + source;

    private (bool Is, DiagramPicture? Picture) Known(string key) => kept.FindIndex(k => k.Key == key) is >= 0 and var i ? (true, kept[i].Picture) : (false, null);

    private void Keep(string key, DiagramPicture? picture)
    {
        kept.Add((key, picture));
        while (kept.Count > MostKept || (kept.Count > 1 && kept.Sum(k => k.Picture?.Png.Length ?? 0) > MostBytes)) kept.RemoveAt(0);
    }

    private async Task<IDiagramPage?> Opened(string html)
    {
        var opening = Tried(() => open(html));
        if (await Task.WhenAny(opening, Task.Delay(Patience)) == opening) return await opening;
        _ = Late();
        return null;

        async Task Late() => (await opening)?.Dispose();
    }

    /// <summary>What the system's web view throws, where it is not there or ends, is no picture.</summary>
    private static async Task<T?> Tried<T>(Func<Task<T?>> work) where T : class
    {
        try { return await work(); }
        catch (Exception) { return null; }
    }

    private async Task Rest(CancellationTokenSource until)
    {
        try { await Task.Delay(Idle, until.Token); }
        catch (OperationCanceledException) { return; }
        if (resting == until) Close();
    }

    private void Close()
    {
        page?.Dispose();
        page = null;
    }
}
