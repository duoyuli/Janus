using Janus.Wire;

namespace Janus.State;

/// <summary>A store that keeps what it shows up to date with the server's global stream. The composition root registers each once
/// (`AppStore.Listen`); a store says itself which notices it reads again on, so the stream names no feature.</summary>
public interface IStreamListener
{
    /// <summary>Read again what <paramref name="notice"/> changed, of what this store has read.</summary>
    Task Heard(StreamNotice notice) => Task.CompletedTask;
    /// <summary>Read again everything this store keeps up to date: the stream was away or lagged, or the language changed. What only shows once its
    /// page has, only once it has.</summary>
    Task ReadAll() => Task.CompletedTask;
    /// <summary>The root read the record lists again.</summary>
    Task ListsRead() => Task.CompletedTask;
}
