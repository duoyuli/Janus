using Janus.Base;
using Janus.Wire;

namespace Janus.State;

/// <summary>Reading what a page shows, and changing it on the server.</summary>
public sealed partial class AppStore
{
    /// <summary>Read <paramref name="path"/> into something a page shows (<paramref name="now"/>, put by <paramref name="put"/>). Before anything is read the page shows the read on its way, then
    /// what came or why it did not, with 「重试」 there; a later read that fails keeps what was read and shows as a problem instead.</summary>
    /// <param name="key">What is read: a newer read of the same goes before an older one that answers late.</param>
    /// <param name="context">What failed, as the page says it.</param>
    public async Task Load<T>(string key, string path, string context, Func<Loadable<T>> now, Action<Loadable<T>> put, Func<Json, T> read) where T : class
    {
        var first = now().Value is null;
        if (first) put(new Loadable<T>.Loading());
        var n = order.Begin(key);
        try
        {
            var answer = await Api.Get(path, stop: closed.Token);
            if (!order.Land(key, n)) return;
            ReadWorked(key);
            put(new Loadable<T>.Loaded(read(answer)));
        }
        catch (OperationCanceledException)
        {
            // The app let this store go.
        }
        catch (ApiException e)
        {
            if (order.Superseded(key, n)) return;
            if (first) put(new Loadable<T>.Failed(Problem.Of(e) with { Context = context }));
            else Fail(e, context, key, () => Load(key, path, context, now, put, read));
        }
    }

    /// <summary>One request that changes something on the server, then <paramref name="then"/> (what shows it, read again at once rather than wait for the stream), whether the server took it or not.
    /// A refusal shows as a problem under <paramref name="failed"/>. The server's answer, or null when it refused. When the service is not reached, that is known before
    /// <paramref name="then"/> has found the same: what waits for the answer is free again.</summary>
    public async Task<Json?> Mutate(Func<Api, Task<Json>> ask, string? failed = null, Func<Task>? then = null)
    {
        Json? answer = null;
        try
        {
            answer = await ask(Api);
            Reached(failed);
        }
        catch (ApiException e)
        {
            Fail(e, failed);
            if (e.Status == 0)
            {
                _ = then?.Invoke();
                return null;
            }
        }
        if (then is not null) await then();
        return answer;
    }
}
