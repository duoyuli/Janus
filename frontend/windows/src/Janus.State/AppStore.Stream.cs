using Janus.Base;
using Janus.Wire;

namespace Janus.State;

/// <summary>The server's global stream and what is read again once news comes.</summary>
public sealed partial class AppStore
{
    private readonly List<Listening> listeners = [];
    private Task? following;
    private News news;
    private Task? reading;

    /// <summary>How long after the stream ended it is opened again.</summary>
    internal TimeSpan Reconnect { get; init; } = TimeSpan.FromSeconds(2);
    /// <summary>How long news is gathered for one read of it.</summary>
    internal TimeSpan Gather { get; init; } = TimeSpan.FromMilliseconds(300);

    /// <summary>Since when the stream has been down, until it is open again: a moment of it is a restart, a while of it is said.</summary>
    public DateTime? ServiceLostAt { get; private set => Set(ref field, value); }

    /// <summary>Register the stores that follow the stream along with the root: the composition root does it once.</summary>
    public void Listen(params ReadOnlySpan<IStreamListener> stores)
    {
        foreach (var store in stores) listeners.Add(new(store, Gather));
    }

    /// <summary>Follow every record through the server's stream instead of polling: each notice goes to the root's own reads, then to every store registered,
    /// which reads at its own pace: no notice waits for what the ones before it had read.
    /// When the stream opens or lags, everything is read once; when it ends, it is opened again.</summary>
    private async Task Follow()
    {
        while (!closed.IsCancellationRequested)
        {
            try
            {
                await foreach (var item in Api.All(closed.Token))
                {
                    if (item.Name == "ready")
                    {
                        ServiceLostAt = null;
                        // A read that failed only because the service was gone is done again now; what the person asked for then was not done, and stays said.
                        Drop(r => r.Problem.From == Problem.Origin.Unreachable && r.Key is not null);
                        await SendLanguage();
                        await ReadAll();
                    }
                    else if (item.Lagged) await ReadAll();
                    else if (StreamNotice.Of(item) is { } notice)
                    {
                        Heard(notice);
                        foreach (var listener in listeners.ToArray()) listener.Take(notice, closed.Token);
                    }
                }
            }
            catch (Exception e) when (e is HttpRequestException or IOException or ApiException or OperationCanceledException)
            {
                // The server restarted, or is gone for a moment: again below.
            }
            if (closed.IsCancellationRequested) return;
            ServiceLostAt ??= DateTime.UtcNow;
            await Task.Delay(Reconnect);
        }
    }

    /// <summary>What the root reads again on <paramref name="notice"/>.</summary>
    private void Heard(StreamNotice notice)
    {
        // An update waits until the runs are quiet; what the steward does only makes it ask again.
        if (notice is StreamNotice.Run or StreamNotice.Event) Services.Updater.RunNews();
        else Services.Updater.LookAgain();
        if (notice is StreamNotice.Event e) OpenPublished(e);
        switch (notice)
        {
            case StreamNotice.Run or StreamNotice.Event or StreamNotice.Thing { What: StreamNotice.Things.Inbox }: Note(News.Lists); break;
            // Its check may be the first step of 「开始使用 Janus」 done.
            case StreamNotice.Agent: Note(News.Setup | News.Lists); break;
            case StreamNotice.Thing { What: StreamNotice.Things.Presets }: Note(News.Setup); break;
            // 项目主控 is an employee: while they cannot work, a project's row of Loops says those are stopped.
            case StreamNotice.Thing { What: StreamNotice.Things.Projects or StreamNotice.Things.Employees }: Note(News.Setup | News.Lists); break;
            case StreamNotice.Thing { What: StreamNotice.Things.TimeZone }: Note(News.All); break;
            case StreamNotice.Thing { What: StreamNotice.Things.Library }: LibraryChanges++; break;
        }
    }

    /// <summary>Tell the service the language the app is used in: what it tells agents in the runs created from now on is in it. Not said when it fails: it is sent
    /// again as soon as the stream opens.</summary>
    private async Task SendLanguage()
    {
        try { await Api.Put("/api/language", Json.Of(("language", L.ServerLanguage)), closed.Token); }
        catch (Exception e) when (e is ApiException or OperationCanceledException) { }
    }

    /// <summary>The interface language changed: tell the server, and read again what it writes in that language.</summary>
    public async Task LanguageChanged()
    {
        await SendLanguage();
        await Task.WhenAll(LoadMeta(), ReadAll());
        Tell(nameof(LanguageChanged));
    }

    /// <summary>The app writes its times in another zone from now on: those on the page are written again.</summary>
    public void TimesChanged() => Tell(nameof(TimesChanged));

    /// <summary>Read again everything the stream keeps up to date.</summary>
    public async Task ReadAll()
    {
        await Task.WhenAll(LoadSetup(), LoadSidebar());
        foreach (var listener in listeners.ToArray()) await listener.Store.ReadAll();
    }

    [Flags]
    private enum News { None = 0, Setup = 1, Lists = 2, All = 4 }

    /// <summary>Gather what notices changed for one read a moment later. Only one such read runs at a time: the notices of many changes at once neither hold up the
    /// stream nor read the same again each.</summary>
    private void Note(News more)
    {
        news |= more;
        if (reading is null or { IsCompleted: true }) reading = Catch();
    }

    private async Task Catch()
    {
        while (news != News.None)
        {
            await Task.Delay(Gather);
            if (closed.IsCancellationRequested) return;
            var gathered = news;
            news = News.None;
            if (gathered.HasFlag(News.All))
            {
                await ReadAll();
                continue;
            }
            if (gathered.HasFlag(News.Setup)) await LoadSetup();
            if (gathered.HasFlag(News.Lists)) await LoadSidebar();
        }
    }
}
