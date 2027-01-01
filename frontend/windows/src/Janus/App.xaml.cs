using System.Reflection;
using Janus.Base;
using Janus.Design;
using Janus.Driver;
using Janus.Platform;
using Janus.Shell;
using Janus.State;
using Janus.Wire;
using Microsoft.UI.Xaml;

namespace Janus.App;

/// <summary>The composition root: what the app is made of is chosen here, once, and handed down.</summary>
public sealed partial class App : Application, IDrawingWatch
{
    private readonly IReadOnlyDictionary<string, string> env;
    private readonly OnlyOne only;
    private readonly JanusHome home;
    private AppModel? model;
    private MainWindow? window;

    public App(IReadOnlyDictionary<string, string> env, OnlyOne only)
    {
        (this.env, this.only) = (env, only);
        home = JanusHome.Current(env);
        InitializeComponent();
        UnhandledException += (_, e) => Note(e.Exception);
    }

    protected override void OnLaunched(LaunchActivatedEventArgs args)
    {
        // A test's app keeps its settings apart (JANUS_DEFAULTS_SUITE).
        var defaults = new Defaults(home.Settings(env.GetValueOrDefault("JANUS_DEFAULTS_SUITE") is { Length: > 0 } suite ? suite : "settings"));
        LanguageSettings.Shared.Keep(defaults);
        var driver = Snapshots.Of(env);
        var real = driver is null ? new WindowsEffects() : null;
        var version = Assembly.GetExecutingAssembly().GetCustomAttribute<AssemblyInformationalVersionAttribute>()?.InformationalVersion ?? "0";
        InstalledApps.SayVersion(version, AppContext.BaseDirectory);
        var backend = new Backend(home, env, new WindowsServices(), Ask, version, AppContext.BaseDirectory);
        var updater = driver is null ? Updates(version, defaults) : driver.Updates.Of(env.GetValueOrDefault("JANUS_E2E_UPDATES"), Keys(), version, AppContext.BaseDirectory, defaults);
        // One run from source is not where it was tomorrow: Windows is not asked to open it.
        IStartup? startup = driver is not null ? driver.Startup : version == "0" ? null : new WindowsStartup(Environment.ProcessPath!);
        // One run from source would leave its name with Windows, and nobody to take it away.
        INotifications? notifications = driver is not null ? driver.Notifications : version != "0" && new NotificationId(Environment.ProcessPath!).Register() ? new WindowsNotifications() : null;
        model = new AppModel(backend, new((ISystemEffects?)real ?? driver!.Effects, defaults, version, startup) { Updater = updater, Notifier = new(notifications), Diagrams = new(html => DiagramPage.Open(html, home.WebView)) }, address => new Api(address, home.Token));
        var putAway = model.OpensPutAway(Format.NowMs());
        window = new(model, putAway);
        if (real is not null) real.Window = window;
        if (putAway) _ = ComeUnlessInTray(window);
        else window.Activate();
        only.Listen(() => window.DispatcherQueue.TryEnqueue(() => window.Come()));
        updater.IsBusy = async () => model?.Stores is not { } stores || await stores.Root.BusyForUpdate();
        updater.Leave = () =>
        {
            model.EndForUpdate(putAway: !window.AppWindow.IsVisible, Format.NowMs());
            window.Leave();
        };
        updater.Start();
        driver?.Start(model, window);
        _ = model.Start();
    }

    /// <summary>Without its icon by the clock nothing would bring it out.</summary>
    private static async Task ComeUnlessInTray(MainWindow window)
    {
        if (!await window.StaysInTray()) window.Activate();
    }

    /// <summary>Only a released Janus that was installed updates itself: one run from source or packed by hand names no place its releases are
    /// (`JanusUpdateRepo`, set by scripts/package.py).</summary>
    private static Updater Updates(string version, Defaults defaults)
    {
        var http = new HttpClient();
        return Packed("JanusUpdateRepo") is not { } repo || Keys() is not { } keys || VelopackInstaller.Running(http) is not { } installer
            ? new(version, AppContext.BaseDirectory, defaults)
            : new(version, AppContext.BaseDirectory, defaults, new(http, new($"https://api.github.com/repos/{repo}"), keys), installer);
    }

    /// <summary>The keys the app was packed with. Nothing it is started with puts others in their place.</summary>
    private static UpdateKeys? Keys() => Packed("JanusUpdateKey") is { } key && Packed("JanusUpdateKeySpare") is { } spare ? new(key, spare) : null;

    private static string? Packed(string what) =>
        Assembly.GetExecutingAssembly().GetCustomAttributes<AssemblyMetadataAttribute>().FirstOrDefault(a => a.Key == what)?.Value is { Length: > 0 } said ? said : null;

    /// <summary>`/api/meta` of whatever answers at <paramref name="address"/>, asked with this home's token: a Janus of another home lets it not in.</summary>
    private async Task<Json?> Ask(Uri address)
    {
        using var api = new Api(address, home.Token);
        try { return await api.Get("/api/meta", TimeSpan.FromSeconds(1.5)); }
        catch (ApiException) { return null; }
    }

    public void CouldNotDraw(string part, Exception why)
    {
        if (model?.Stores?.Root.CouldNotDraw(part, why) ?? true) Note(why);
    }

    public void Drew(string part) => model?.Stores?.Root.Drew(part);

    /// <summary>What ended the app or kept a part of it from being drawn, for the person's report.</summary>
    private void Note(Exception e)
    {
        try
        {
            Directory.CreateDirectory(home.Logs);
            File.AppendAllText(home.AppLog, $"{DateTime.Now:O} {e}\n");
        }
        catch (IOException)
        {
            // Nowhere to write: nothing more can be done about it.
        }
    }
}
