using Janus.Base;

namespace Janus.Platform;

/// <summary>
/// The app's own updates, by the Mac app's rules. It looks shortly after launch and every five minutes. With automatic updates on (the default) a new version is
/// fetched as soon as it is found, and installed once nothing is at work; off, the person says when. Either way they can install it at once.
/// The service is stopped first and the app ends; the updater swaps the folder and opens the app again. When that did not work the old
/// version opens, which says so and does not try by itself again until the next launch.
/// Used on the window's thread only.
/// </summary>
// @project-doc docs/architecture/20261227-windows_app.md#updates
public sealed partial class Updater : Observable
{
    public abstract record Phase
    {
        private Phase() { }
        public sealed record Idle : Phase;
        public sealed record Checking : Phase;
        public sealed record UpToDate : Phase;
        public sealed record Available : Phase;
        public sealed record Downloading(double Done) : Phase;
        public sealed record Verifying : Phase;
        /// <summary>Fetched and checked: installed once nothing is at work, or by hand.</summary>
        public sealed record Ready : Phase;
        public sealed record Relaunching : Phase;
        /// <param name="Installing">Whether it was the update that failed, not the look for one.</param>
        public sealed record Failed(bool Installing, Problem Problem) : Phase;

        internal bool IsWorking => this is Downloading or Verifying or Relaunching;
    }

    /// <summary>How long it waits: a test waits less.</summary>
    public sealed record Waits
    {
        public TimeSpan First { get; init; } = TimeSpan.FromSeconds(20);
        public TimeSpan Between { get; init; } = TimeSpan.FromMinutes(5);
        /// <summary>How long the runs stay without news before it is asked whether anything is at work: a run that is only starting has news in that time.</summary>
        public TimeSpan Quiet { get; init; } = TimeSpan.FromSeconds(30);
    }

    private const string AutomaticKey = "janus.autoUpdate", ChannelKey = "janus.updateChannel", TryingKey = "janus.updatingTo";

    private readonly Releases? releases;
    private readonly IUpdateInstaller? installer;
    private readonly Defaults defaults;
    private readonly Waits waits;
    private readonly string notes;
    /// <summary>The version the last launch ended to install, when this is still the one before: it is not installed again by itself.</summary>
    private string? refused;
    private long size;
    private bool started;
    private Task flow = Task.CompletedTask;
    private CancellationTokenSource going = new();
    private CancellationTokenSource? waiting;
    /// <summary>News of the runs: how many came, and the waiting version's ear for the next.</summary>
    private int heard;
    private readonly SemaphoreSlim news = new(0, 1);

    /// <param name="releases">Where its releases are; null for an app that does not update itself: one run from source, or packed on somebody's own machine.</param>
    /// <param name="folder">Where the app is, with what its version changed (release-notes.md).</param>
    public Updater(string version, string folder, Defaults defaults, Releases? releases = null, IUpdateInstaller? installer = null, Waits? waits = null)
    {
        (Current, this.defaults, this.releases, this.installer, this.waits) = (version, defaults, releases, installer, waits ?? new());
        try { notes = File.ReadAllText(Path.Combine(folder, "release-notes.md")); }
        catch (Exception e) when (e is IOException or UnauthorizedAccessException) { notes = ""; }
        var tried = defaults[TryingKey];
        defaults.Set(TryingKey, Json.Null);
        if (!Enabled || !Versions.IsNewer(tried["version"].Str, version)) return;
        refused = tried["version"].Str;
        phase = NotReplaced(Uri.TryCreate(tried["page"].Str, UriKind.Absolute, out var page) ? page : null);
    }

    /// <summary>Whether this app updates itself at all.</summary>
    public bool Enabled => releases is not null && installer is not null;
    public string Current { get; }
    public Phase Now { get => phase; private set { if (Set(ref phase, value)) Tell(nameof(Status)); } }
    private Phase phase = new Phase.Idle();
    public UpdateRelease? Latest { get; private set => Set(ref field, value); }
    /// <summary>On RC, a stable version newer than the one running, when there is no newer candidate: only told of.</summary>
    public string? NewerStable { get; private set => Set(ref field, value); }
    public double? CheckedAt { get; private set => Set(ref field, value); }

    /// <summary>What there is to read of what changed: the newer version, then the one running.</summary>
    public IReadOnlyList<VersionNotes> VersionNotes =>
        [.. Latest is { } next ? [new VersionNotes(next.Version, next.Notes, next.Page)] : Array.Empty<VersionNotes>(), .. notes.Length > 0 ? [new VersionNotes(Current, notes)] : Array.Empty<VersionNotes>()];

    /// <summary>Whether something is at work that reopening the app would cut off, as the service says now; until it can be asked, it counts as busy.</summary>
    public Func<Task<bool>> IsBusy { get; set; } = () => Task.FromResult(true);
    /// <summary>Stops the service the app started and ends the app, without asking again.</summary>
    public Action Leave { get; set; } = () => { };

    /// <summary>Fetch a new version as soon as it is found and install it once nothing is at work; on unless turned off.</summary>
    public bool Automatic
    {
        get => defaults.String(AutomaticKey) != "off";
        set
        {
            if (value == Automatic) return;
            defaults.Set(AutomaticKey, value ? "on" : "off");
            if (!value) waiting?.Cancel();
            else if (Now is Phase.Ready) _ = ReplaceWhenQuiet();
            Tell();
            Tell(nameof(Status));
        }
    }

    /// <summary>The channel this computer follows; stable unless chosen. Changing it drops what the other one had, found or fetched.</summary>
    public Channel Following
    {
        get => defaults.String(ChannelKey) == "rc" ? Channel.Rc : Channel.Stable;
        set
        {
            if (value == Following || Now is Phase.Relaunching) return;
            defaults.Set(ChannelKey, value == Channel.Rc ? "rc" : "stable");
            if (Enabled) _ = FollowAnew();
            Tell();
            Tell(nameof(Status));
        }
    }

    public async void Start()
    {
        if (!Enabled || started) return;
        started = true;
        await Task.Delay(waits.First);
        while (true)
        {
            await Check();
            await Task.Delay(waits.Between);
        }
    }

    /// <summary>Look for a newer release of the channel. What came of it is shown where the update page reads it; nothing pops up.</summary>
    public Task Check()
    {
        if (!Enabled || Now.IsWorking) return Task.CompletedTask;
        if (Now is not Phase.Ready) return Run(Look);
        LookAgain();
        return Task.CompletedTask;
    }

    /// <summary>Fetch the latest release and check it.</summary>
    public Task Download() => Enabled && !Now.IsWorking && Now is not Phase.Ready ? Run(Bring) : Task.CompletedTask;

    /// <summary>Do again what failed.</summary>
    public Task Retry()
    {
        if (Now is not Phase.Failed(var installing, _)) return Task.CompletedTask;
        refused = null;
        return !installing ? Check() : Run(async stop =>
        {
            if (Latest is null) await Look(stop);
            if (Latest is not null && Now is not Phase.Ready) await Bring(stop);
        });
    }

    /// <summary>Install what is here, now: the person asked for it.</summary>
    public void Install()
    {
        if (Now is not Phase.Ready || Latest is not { } release) return;
        waiting?.Cancel();
        Now = new Phase.Relaunching();
        try
        {
            // Its page too: the version that opens again may not reach GitHub to ask for it.
            defaults.Set(TryingKey, Json.Of(("version", release.Version), ("page", release.Page?.AbsoluteUri)));
            installer!.Replace(release);
        }
        catch (Exception e)
        {
            defaults.Set(TryingKey, Json.Null);
            Fail(e, release);
            return;
        }
        Leave();
    }

    /// <summary>News of some run, from the service's stream: a version waiting for quiet starts its quiet time again, or looks again if it found work.</summary>
    public void RunNews()
    {
        heard++;
        LookAgain();
    }

    /// <summary>Something else may have ended: a version that found work asks again. The quiet time is not started over, so the steward's own small steps never
    /// hold an update off for good.</summary>
    public void LookAgain()
    {
        if (news.CurrentCount == 0) news.Release();
    }

    /// <summary>Do <paramref name="step"/>, or wait for the one that goes on: one at a time.</summary>
    private Task Run(Func<CancellationToken, Task> step) => flow.IsCompleted ? flow = Guarded(step, going.Token) : flow;

    private static async Task Guarded(Func<CancellationToken, Task> step, CancellationToken stop)
    {
        try { await step(stop); }
        catch (OperationCanceledException) when (stop.IsCancellationRequested) { }
    }

    private async Task FollowAnew()
    {
        going.Cancel();
        waiting?.Cancel();
        var mine = going = new();
        var old = flow;
        (Latest, NewerStable, refused) = (null, null, null);
        Now = new Phase.Checking();
        await (flow = Guarded(async stop =>
        {
            await old;
            stop.ThrowIfCancellationRequested();
            await Look(stop);
        }, mine.Token));
    }

    private async Task Look(CancellationToken stop)
    {
        Now = new Phase.Checking();
        try
        {
            var (release, stable) = await releases!.Find(Following, Current, stop);
            stop.ThrowIfCancellationRequested();
            (CheckedAt, NewerStable, Latest) = (Format.NowMs(), stable, release);
            if (release is null)
            {
                Now = new Phase.UpToDate();
                return;
            }
            size = installer!.Size(release);
            // It was tried and the old version came back: over and over, it would never let the person work.
            Now = refused == release.Version ? NotReplaced(release.Page) : new Phase.Available();
        }
        catch (Exception e) when (!stop.IsCancellationRequested)
        {
            Now = new Phase.Failed(false, e is UpdateException ? new(e.Message, L.Text("过一会儿再试。")) { Owner = Problem.Party.Wait } : Problem.Of(e));
            return;
        }
        if (Now is Phase.Available && Automatic) await Bring(stop);
    }

    private async Task Bring(CancellationToken stop)
    {
        if (Latest is not { } release) return;
        size = installer!.Size(release);
        Now = new Phase.Downloading(0);
        // Heard on this thread; what arrives late, of a step that is over, changes nothing.
        var done = new Progress<double>(part =>
        {
            if (!stop.IsCancellationRequested && Now is Phase.Downloading) Now = part < 1 ? new Phase.Downloading(part) : new Phase.Verifying();
        });
        try
        {
            await installer.Bring(release, ((IProgress<double>)done).Report, stop);
            stop.ThrowIfCancellationRequested();
        }
        catch (Exception e) when (!stop.IsCancellationRequested)
        {
            Fail(e, release);
            return;
        }
        Now = new Phase.Ready();
        if (Automatic) _ = ReplaceWhenQuiet();
    }

    private void Fail(Exception e, UpdateRelease release)
    {
        var title = e is HttpRequestException or IOException or OperationCanceledException ? L.Text("下载没有完成") : e.Message;
        Now = new Phase.Failed(true, new(title, L.Text("再试一次。一直不行的话，在浏览器中打开发布页，下载安装包手动装。"), e.Message)
        {
            Actions = ByHand(release.Page),
        });
    }

    /// <summary>The app ended to be replaced, and it is the old one that opened again.</summary>
    private static Phase.Failed NotReplaced(Uri? page) =>
        new(true, new(L.Text("新版本没能换上，还在用原来的版本"), L.Text("点「重试」。一直不行的话，在浏览器中打开发布页，下载安装包手动装。")) { Actions = ByHand(page) });

    /// <summary>Where to get a version that does not install itself.</summary>
    private static Many<Problem.Button> ByHand(Uri? page) => page is null ? [] : [new(L.Text("打开发布页"), new Problem.Target.Link(page))];

    /// <summary>Wait for a while without news of any run, then ask whether anything is at work; while something is, wait for the next news and start again.</summary>
    private async Task ReplaceWhenQuiet()
    {
        waiting?.Cancel();
        var mine = waiting = new();
        try
        {
            while (true)
            {
                int before;
                do
                {
                    before = heard;
                    await Task.Delay(waits.Quiet, mine.Token);
                }
                while (heard != before);
                // What came until now was in the quiet time.
                while (news.CurrentCount > 0) await news.WaitAsync(mine.Token);
                if (!await IsBusy()) break;
                await news.WaitAsync(mine.Token);
            }
        }
        catch (OperationCanceledException)
        {
            return;
        }
        if (!mine.IsCancellationRequested && Automatic) Install();
    }
}
