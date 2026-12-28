using System.Net;
using System.Text;
using Janus.Base;
using Janus.Wire;

namespace Janus.Tests;

public sealed class ApiTests
{
    private static async Task<List<StreamItem>> Read(string text, int at = 7)
    {
        var items = new List<StreamItem>();
        await foreach (var item in Api.Items(new Slow(Encoding.UTF8.GetBytes(text), at), TestContext.Current.CancellationToken)) items.Add(item);
        return items;
    }

    /// <summary>Hands out a few bytes at a time, cutting through lines and characters.</summary>
    private sealed class Slow(byte[] all, int at) : MemoryStream(all)
    {
        public override ValueTask<int> ReadAsync(Memory<byte> buffer, CancellationToken cancellationToken = default) => base.ReadAsync(buffer[..Math.Min(at, buffer.Length)], cancellationToken);
    }

    [Fact]
    public async Task A_stream_is_cut_at_line_feeds_alone()
    {
        var items = await Read(": keep-alive\n\ndata: {\"text\":\"一\u2028二\u0085三\"}\n\nevent: run\ndata: {\"run\":\"r1\"}\n\nevent: lagged\ndata: 5\n\ndata: not json\n\nevent: ready\ndata: {}\n");
        Assert.Equal(["", "run", "lagged", "ready"], items.Select(i => i.Name));
        Assert.Equal("一\u2028二\u0085三", items[0].Content["text"].Str);
        Assert.True(items[2].Lagged);
    }

    [Fact]
    public void A_notice_this_app_does_not_know_is_passed_over()
    {
        Assert.Null(StreamNotice.Of(new("hologram", Json.Of())));
        Assert.Equal(new StreamNotice.Run("r1"), StreamNotice.Of(new("run", Json.Parse("""{"run":"r1","loop":"","later":1}"""))));
        Assert.Equal(new StreamNotice.Run("r1", "l1"), StreamNotice.Of(new("run", Json.Parse("""{"run":"r1","loop":"l1"}"""))));
    }

    [Fact]
    public async Task A_refusal_carries_the_servers_problem_and_words()
    {
        var service = new FakeService();
        service.Says("/api/x", """{"error":{"title":"不行","fix":"换一个"},"message":"不行：换一个"}""", HttpStatusCode.Conflict);
        using var api = new Api(new("http://127.0.0.1:1"), () => null, service);
        LanguageSettings.Shared.Selection = AppLanguage.Chinese;
        var e = await Assert.ThrowsAsync<ApiException>(() => api.Get("/api/x", stop: TestContext.Current.CancellationToken));
        Assert.Equal((409, "不行：换一个", "换一个"), (e.Status, e.Message, e.Problem!.Fix));
        service.Gone = true;
        e = await Assert.ThrowsAsync<ApiException>(() => api.Get("/api/x", stop: TestContext.Current.CancellationToken));
        Assert.Equal(0, e.Status);
        Assert.Equal(Problem.Origin.Unreachable, Problem.Of(e).From);
    }
}
