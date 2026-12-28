using System.Net.Http.Headers;
using System.Runtime.CompilerServices;
using System.Text;
using System.Text.Json;
using Janus.Base;

namespace Janus.Wire;

/// <summary>One message of an event stream: an unnamed one (a record's event) has no name; `lagged` says some were lost, after
/// which the caller reads again what it follows.</summary>
public readonly record struct StreamItem(string Name, Json Content)
{
    public bool Lagged => Name == "lagged";
}

/// <summary>The orchestrator's HTTP API. Every page reads and writes through it.</summary>
public sealed class Api : IDisposable
{
    private readonly Func<string?> token;
    private readonly HttpClient requests;
    private readonly HttpClient streams;

    public Uri Base { get; }

    /// <summary>How long a request may take unless it says otherwise.</summary>
    public static readonly TimeSpan Patience = TimeSpan.FromSeconds(60);

    /// <summary>The service at <paramref name="address"/>, asked with the token <paramref name="token"/> reads
    /// (`JanusHome.Token`). A test puts its own <paramref name="handler"/> in place of the network.</summary>
    public Api(Uri address, Func<string?> token, HttpMessageHandler? handler = null)
    {
        Base = address;
        this.token = token;
        // The service is this computer's own: a proxy the system is set to is not asked for it.
        handler ??= new SocketsHttpHandler { UseProxy = false };
        requests = new(handler, disposeHandler: false) { Timeout = Timeout.InfiniteTimeSpan };
        // A stream stays open for as long as it is followed.
        streams = new(handler) { Timeout = Timeout.InfiniteTimeSpan };
    }

    public void Dispose()
    {
        requests.Dispose();
        streams.Dispose();
    }

    /// <summary>The address of <paramref name="path"/>, in the app's language: the server writes every view's words in the `lang` it is
    /// asked in, so every request says it, here and nowhere else.</summary>
    private Uri Url(string path) => new(Base, $"{path}{(path.Contains('?', StringComparison.Ordinal) ? '&' : '?')}lang={L.ServerLanguage}");

    public static string Q(string s) => Uri.EscapeDataString(s);

    public Task<Json> Get(string path, TimeSpan? patience = null, CancellationToken stop = default) => Send(HttpMethod.Get, path, null, patience, stop);

    public Task<Json> Post(string path, Json body, TimeSpan? patience = null, CancellationToken stop = default) => Send(HttpMethod.Post, path, body, patience, stop);

    public Task<Json> Put(string path, Json body, CancellationToken stop = default) => Send(HttpMethod.Put, path, body, null, stop);

    public Task<Json> Delete(string path, TimeSpan? patience = null, CancellationToken stop = default) => Send(HttpMethod.Delete, path, null, patience, stop);

    /// <summary>The body of a successful answer; a refused one throws the orchestrator's message (`ApiException`).</summary>
    private async Task<Json> Send(HttpMethod method, string path, Json? body, TimeSpan? patience, CancellationToken stop)
    {
        var bytes = await Bytes(method, path, body, patience, stop);
        try
        {
            // A long record's view is megabytes: read off the window's thread.
            return bytes.Length < 64 * 1024 ? Json.Parse(bytes) : await Task.Run(() => Json.Parse(bytes), stop);
        }
        catch (JsonException e)
        {
            throw new ApiException(200, e.Message, inner: e);
        }
    }

    /// <summary>Raw bytes of an answer (a digital employee's picture).</summary>
    public Task<byte[]> Data(string path, CancellationToken stop = default) => Bytes(HttpMethod.Get, path, null, null, stop);

    private async Task<byte[]> Bytes(HttpMethod method, string path, Json? body, TimeSpan? patience, CancellationToken stop)
    {
        using var request = Request(method, path);
        if (body is not null)
        {
            request.Content = new ByteArrayContent(body.Utf8());
            request.Content.Headers.ContentType = new("application/json");
        }
        using var limit = CancellationTokenSource.CreateLinkedTokenSource(stop);
        limit.CancelAfter(patience ?? Patience);
        try
        {
            using var answer = await requests.SendAsync(request, limit.Token);
            var bytes = await answer.Content.ReadAsByteArrayAsync(limit.Token);
            return answer.IsSuccessStatusCode ? bytes : throw ApiException.Refused((int)answer.StatusCode, bytes);
        }
        catch (Exception e) when (e is HttpRequestException or IOException or OperationCanceledException && !stop.IsCancellationRequested)
        {
            throw new ApiException(0, L.Text($"连不上 Janus 服务：{e.Message}"), inner: e);
        }
    }

    private HttpRequestMessage Request(HttpMethod method, string path)
    {
        var request = new HttpRequestMessage(method, Url(path));
        if (token() is { } known) request.Headers.Authorization = new AuthenticationHeaderValue("Bearer", known);
        return request;
    }

    /// <summary>News of every record (`GET /api/stream`).</summary>
    public IAsyncEnumerable<StreamItem> All(CancellationToken stop) => Follow("/api/stream", stop);

    /// <summary>A record's events after number <paramref name="after"/> (`GET {record}/stream`).</summary>
    public IAsyncEnumerable<StreamItem> Record(string record, int after, CancellationToken stop) => Follow($"{record}/stream?after={after}", stop);

    private async IAsyncEnumerable<StreamItem> Follow(string path, [EnumeratorCancellation] CancellationToken stop)
    {
        using var request = Request(HttpMethod.Get, path);
        using var answer = await streams.SendAsync(request, HttpCompletionOption.ResponseHeadersRead, stop);
        if (!answer.IsSuccessStatusCode) throw new ApiException((int)answer.StatusCode, L.Text($"事件流打开失败（HTTP {(int)answer.StatusCode}）"));
        await using var bytes = await answer.Content.ReadAsStreamAsync(stop);
        await foreach (var item in Items(bytes, stop)) yield return item;
    }

    /// <summary>Each message of the event stream <paramref name="bytes"/>, as it comes. A line ends at "\n" alone: what people and agents
    /// write can hold U+2028 and U+0085, which JSON leaves as they are and other line readers end a line at.</summary>
    internal static async IAsyncEnumerable<StreamItem> Items(Stream bytes, [EnumeratorCancellation] CancellationToken stop = default)
    {
        var name = "";
        var line = new MemoryStream();
        var buffer = new byte[16 * 1024];
        while (await bytes.ReadAsync(buffer, stop) is var read && read > 0)
        {
            var from = 0;
            while (from < read)
            {
                var end = Array.IndexOf(buffer, (byte)'\n', from, read - from);
                line.Write(buffer, from, (end < 0 ? read : end) - from);
                if (end < 0) break;
                from = end + 1;
                var written = line.GetBuffer().AsMemory(0, (int)line.Length);
                line.SetLength(0);
                if (After(written, "event:"u8, out var named)) name = Encoding.UTF8.GetString(named.Span).Trim();
                else if (After(written, "data:"u8, out var data))
                {
                    if (Read(data, name) is { } item) yield return item;
                    name = "";
                }
            }
        }
    }

    /// <summary>Whether <paramref name="line"/> starts with <paramref name="prefix"/>, and what follows it.</summary>
    private static bool After(ReadOnlyMemory<byte> line, ReadOnlySpan<byte> prefix, out ReadOnlyMemory<byte> rest)
    {
        var starts = line.Span.StartsWith(prefix);
        rest = starts ? line[prefix.Length..] : default;
        return starts;
    }

    private static StreamItem? Read(ReadOnlyMemory<byte> data, string name)
    {
        if (name == "lagged") return new(name, Json.Null);
        try { return new(name, Json.Parse(data)); }
        catch (JsonException) { return null; }
    }
}
