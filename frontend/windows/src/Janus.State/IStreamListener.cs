using Janus.Base;
using Janus.Wire;

namespace Janus.State;

/// <summary>A store that keeps what it shows up to date with the server's global stream. The composition root registers each once
/// (`AppStore.Listen`); a store says itself which notices it reads again on, so the stream names no feature.</summary>
public interface IStreamListener
{
    /// <summary>Read again what <paramref name="notices"/> changed, of what this store has read: one read for all of them, which came together or while the last read
    /// was under way.</summary>
    Task Heard(IReadOnlyList<StreamNotice> notices) => Task.CompletedTask;
    /// <summary>Read again everything this store keeps up to date: the stream was away or lagged, or the language changed. What only shows once its
    /// page has, only once it has.</summary>
    Task ReadAll() => Task.CompletedTask;
    /// <summary>The root read the record lists again.</summary>
    Task ListsRead() => Task.CompletedTask;
}

/// <summary>A store registered, with the notices it has not heard yet. It hears the first at once and the rest in batches, apart from the stream and the other stores: a server busy
/// with its Agents would otherwise hold up everything behind them.</summary>
internal sealed class Listening(IStreamListener store, TimeSpan gather)
{
    private List<StreamNotice> waiting = [];
    private bool hearing;

    public IStreamListener Store => store;

    public async void Take(StreamNotice notice, CancellationToken closed)
    {
        waiting.Add(notice);
        if (hearing) return;
        hearing = true;
        try
        {
            while (waiting.Count > 0 && !closed.IsCancellationRequested)
            {
                var notices = waiting;
                waiting = [];
                try { await store.Heard(notices); }
                catch (Exception e) when (e is HttpRequestException or IOException or ApiException or OperationCanceledException)
                {
                    // The server is gone for a moment: everything is read again once the stream is back.
                }
                // What comes right behind is read together.
                await Task.Delay(gather, CancellationToken.None);
            }
        }
        finally { hearing = false; }
    }
}
