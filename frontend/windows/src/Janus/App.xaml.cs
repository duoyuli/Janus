using System.Collections;
using System.Reflection;
using Janus.Base;
using Janus.Driver;
using Janus.Platform;
using Janus.Shell;
using Janus.State;
using Janus.Wire;
using Microsoft.UI.Xaml;

namespace Janus.App;

/// <summary>The composition root: what the app is made of is chosen here, once, and handed down.</summary>
public sealed partial class App : Application
{
    private readonly IReadOnlyDictionary<string, string> env;
    private readonly JanusHome home;
    private MainWindow? window;

    public App()
    {
        env = Environment.GetEnvironmentVariables().Cast<DictionaryEntry>().ToDictionary(v => (string)v.Key, v => (string)v.Value!, StringComparer.OrdinalIgnoreCase);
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
        var backend = new Backend(home, env, new WindowsServices(), Ask, version, AppContext.BaseDirectory);
        // One run from source is not where it was tomorrow: Windows is not asked to open it.
        IStartup? startup = driver is not null ? driver.Startup : version == "0" ? null : new WindowsStartup(Environment.ProcessPath!);
        var model = new AppModel(backend, new((ISystemEffects?)real ?? driver!.Effects, defaults, version, startup), address => new Api(address, home.Token));
        window = new(model);
        if (real is not null) real.Window = window;
        window.Activate();
        driver?.Start(model, window);
        _ = model.Start();
    }

    /// <summary>`/api/meta` of whatever answers at <paramref name="address"/>, asked with this home's token: a Janus of another home lets it not in.</summary>
    private async Task<Json?> Ask(Uri address)
    {
        using var api = new Api(address, home.Token);
        try { return await api.Get("/api/meta", TimeSpan.FromSeconds(1.5)); }
        catch (ApiException) { return null; }
    }

    /// <summary>What ended the app, for the person's report.</summary>
    private void Note(Exception e)
    {
        try
        {
            Directory.CreateDirectory(home.Logs);
            File.AppendAllText(home.AppLog, $"{DateTime.Now:O} {e}\n");
        }
        catch (IOException)
        {
            // Nowhere to write: the app ends all the same.
        }
    }
}
