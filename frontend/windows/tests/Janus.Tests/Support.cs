using System.Net;
using System.Text;
using Janus.Base;
using Janus.Platform;
using Janus.State;
using Janus.Wire;
using Xunit.Sdk;
using Xunit.v3;

[assembly: Parallelization(Mode = ParallelMode.None)] // The language is one for the process.

namespace Janus.Tests;

/// <summary>The app in <paramref name="language"/> until disposed; Chinese otherwise.</summary>
internal sealed class InLanguage : IDisposable
{
    public InLanguage(AppLanguage language) => LanguageSettings.Shared.Selection = language;
    public void Dispose() => LanguageSettings.Shared.Selection = AppLanguage.Chinese;
}

/// <summary>A folder of a test's own, gone with it.</summary>
internal sealed class Scratch : IDisposable
{
    public string Path { get; } = Directory.CreateTempSubdirectory("janus-app-").FullName;
    public void Dispose() => Directory.Delete(Path, recursive: true);
}

/// <summary>Runs a test as the app runs: one thread, on which what is awaited goes on.</summary>
internal static class OneThread
{
    public static void Run(Func<Task> test)
    {
        LanguageSettings.Shared.Selection = AppLanguage.Chinese;
        var before = SynchronizationContext.Current;
        using var queue = new Queue();
        SynchronizationContext.SetSynchronizationContext(queue);
        try
        {
            var done = test();
            done.ContinueWith(_ => queue.Finish(), TaskScheduler.Default);
            queue.Pump();
            done.GetAwaiter().GetResult();
        }
        finally
        {
            SynchronizationContext.SetSynchronizationContext(before);
        }
    }

    private sealed class Queue : SynchronizationContext, IDisposable
    {
        private readonly System.Collections.Concurrent.BlockingCollection<(SendOrPostCallback Do, object? With)> waiting = [];

        public override void Post(SendOrPostCallback d, object? state)
        {
            try { waiting.Add((d, state)); }
            catch (InvalidOperationException) { /* The test is over. */ }
        }

        public void Finish() => waiting.CompleteAdding();
        public void Pump()
        {
            foreach (var (run, with) in waiting.GetConsumingEnumerable()) run(with);
        }

        public void Dispose() => waiting.Dispose();
    }

    public static async Task Until(Func<bool> holds, string what)
    {
        var end = DateTime.UtcNow.AddSeconds(10);
        while (!holds())
        {
            Assert.True(DateTime.UtcNow < end, $"waited for {what}");
            await Task.Delay(10);
        }
    }
}

/// <summary>A service that answers what the test says, and streams the test writes to.</summary>
internal sealed class FakeService : HttpMessageHandler
{
    public Dictionary<string, Func<HttpRequestMessage, (HttpStatusCode, string)>> Answers { get; } = [];
    /// <summary>What was asked, as `GET /api/setup`, without the language.</summary>
    public List<string> Asked { get; } = [];
    public List<(string Path, Json Body)> Sent { get; } = [];
    /// <summary>What was sent because the person did something, without what looking at a chat sends (`RecordModel.Look`).</summary>
    public IEnumerable<(string Path, Json Body)> Done => Sent.Where(s => s.Body["type"].Str != "open");
    /// <summary>Whose session was asked to open, in order.</summary>
    public IEnumerable<string> Opened => Sent.Where(s => s.Body["type"].Str == "open").Select(s => s.Path);
    public List<PipeStream> Streams { get; } = [];
    /// <summary>The service is gone: nothing is reached.</summary>
    public bool Gone { get; set; }

    public FakeService()
    {
        Says("/api/meta", """{"atWork":[],"version":"0"}""");
        Says("/api/setup", """{"agents":[],"employees":[],"projects":[],"presets":[]}""");
        Says("/api/sidebar", "{}");
        Says("/api/inbox", """{"pending":[]}""");
        Says("/api/language", "{}");
    }

    public void Says(string path, string json, HttpStatusCode status = HttpStatusCode.OK) => Answers[path] = _ => (status, json);

    public int Count(string asked) => Asked.Count(a => a == asked);

    protected override async Task<HttpResponseMessage> SendAsync(HttpRequestMessage request, CancellationToken cancellationToken)
    {
        await Task.Yield();
        if (Gone) throw new HttpRequestException("refused");
        var path = request.RequestUri!.AbsolutePath;
        Assert.Contains("lang=zh", request.RequestUri.Query, StringComparison.Ordinal);
        Asked.Add($"{request.Method} {path}");
        if (request.Content is { } body) Sent.Add((path, Json.Parse(await body.ReadAsByteArrayAsync(cancellationToken))));
        if (path.EndsWith("/stream", StringComparison.Ordinal))
        {
            var stream = new PipeStream();
            Streams.Add(stream);
            return new(HttpStatusCode.OK) { Content = new StreamContent(stream.Reader) };
        }
        var (status, json) = Answers.TryGetValue(path, out var say) ? say(request) : (HttpStatusCode.NotFound, """{"message":"没有"}""");
        return new(status) { Content = new StringContent(json, Encoding.UTF8, "application/json") };
    }

    public NoEffects Effects { get; } = new();

    public Api Api => new(new("http://127.0.0.1:1"), () => "token", this);

    public AppStore Store(Defaults? defaults = null) =>
        new(Api, new(Effects, defaults ?? new())) { Reconnect = TimeSpan.FromMilliseconds(20), Gather = TimeSpan.FromMilliseconds(20) };
}

/// <summary>An open task on <paramref name="service"/>, led by 小明.</summary>
internal sealed class FakeRecord(FakeService service) : IRecord
{
    public List<Json> Sent { get; } = [];
    public bool Arrives { get; set; } = true;
    public AppStore Root { get; } = service.Store();
    public string Path => "/api/runs/r";
    public string Folder => "";
    public (string Id, string Name)? Project { get; init; }
    public Crew? CrewNow { get; init; }
    public Speaker Who(string member) => new(new(member, "小明", Hue.Grey, false, null), false);
    public void OpenSession(SessionTarget session) { }
    public Action<int>? Audited => null;

    public Task<bool> Act(Json body)
    {
        Sent.Add(body);
        return Task.FromResult(Arrives);
    }
}

/// <summary>An event stream a test writes to and ends.</summary>
internal sealed class PipeStream
{
    private readonly System.IO.Pipelines.Pipe pipe = new();
    public Stream Reader => pipe.Reader.AsStream();
    public Task Write(string text) => pipe.Writer.WriteAsync(Encoding.UTF8.GetBytes(text)).AsTask();
    public Task Say(string name, string json) => Write($"event: {name}\ndata: {json}\n\n");
    public void End() => pipe.Writer.Complete();
}

internal sealed class NoEffects : ISystemEffects
{
    public bool Yes { get; set; }
    public Question? Asked { get; private set; }
    public List<Uri> Opened { get; } = [];
    public string? Copied { get; private set; }
    /// <summary>What Windows throws at whatever is opened, shown or picked.</summary>
    public Exception? Refuses { get; set; }
    private T Or<T>(T done) => Refuses is { } no ? throw no : done;

    public void Open(Uri address) => Opened.Add(Or(address));
    /// <summary>An app has the kind of every file.</summary>
    public bool HasApp { get; set; } = true;
    public List<string> Files { get; } = [];

    public bool OpenFile(string path)
    {
        Files.Add(Or(path));
        return HasApp;
    }

    public bool HasObsidian { get; set; }

    public bool OpenInObsidian(Uri address)
    {
        if (Or(HasObsidian)) Opened.Add(address);
        return HasObsidian;
    }

    public int InFront { get; private set; }
    public void LetInFront() => InFront++;

    public string? Revealed { get; private set; }
    public void Reveal(string path) => Revealed = Or(path);
    /// <summary>How many times more another program is found to hold the clipboard.</summary>
    public int HeldFor { get; set; }

    public Task<bool> Copy(string text)
    {
        if (HeldFor > 0)
        {
            HeldFor--;
            throw System.Runtime.InteropServices.Marshal.GetExceptionForHR(unchecked((int)0x800401D0))!;
        }
        Copied = text;
        return Task.FromResult(true);
    }

    public string? Folder { get; set; }
    public Task<string?> PickFolder() => Task.FromResult(Or(Folder));
    public Task<IReadOnlyList<string>> PickInHome(bool folders) => Task.FromResult<IReadOnlyList<string>>(Or<string[]>([]));
    public Task<string?> PickFile(IReadOnlyList<string> types) => Task.FromResult(Or<string?>(null));
    /// <summary>The folder everything is saved in; null when the person does not say where.</summary>
    public string? SaveIn { get; set; }
    public Task<string?> PickSave(string name) => Task.FromResult(Or(SaveIn) is { } folder ? Path.Combine(folder, name) : null);
    public Task<IReadOnlyList<string>> PickFiles(IReadOnlyList<string> types) => Task.FromResult<IReadOnlyList<string>>(Or<string[]>([]));

    public Task<bool> Ask(Question question)
    {
        Asked = question;
        return Task.FromResult(Yes);
    }
}
