namespace Janus.Base;

/// <summary>Where things are in Janus home, as the app needs them. The names are the service's `Layout`
/// (backend/crates/janus-base/src/layout/mod.rs); nothing else in the app joins names onto the home.</summary>
public sealed record JanusHome(string Path)
{
    /// <summary>`JANUS_HOME`, else `.janus` in the person's folder.</summary>
    public static JanusHome Current(IReadOnlyDictionary<string, string> env) =>
        new(env.GetValueOrDefault("JANUS_HOME") is { Length: > 0 } named
            ? System.IO.Path.GetFullPath(named)
            : System.IO.Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.UserProfile), ".janus"));

    private string At(params ReadOnlySpan<string> rel) => System.IO.Path.Combine([Path, .. rel]);

    public string Config => At("config.toml");
    /// <summary>The single-instance lock; it holds the running service's pid.</summary>
    public string PidFile => At("janus.pid");
    /// <summary>The service a source checkout installs here.</summary>
    public string Server => At("bin", "janus.exe");

    public string Logs => At("logs");
    /// <summary>The service's own log.</summary>
    public string JanusLog => At("logs", "janus.log");
    /// <summary>Output of a service the app started.</summary>
    public string ServiceLog => At("logs", "janus.out.log");
    /// <summary>Which service the app that has this file open started.</summary>
    public string OwnService => At("data", "app", "service");
    /// <summary>What stopped the app itself.</summary>
    public string AppLog => At("logs", "app.log");

    /// <summary>The app's own settings (`Defaults`), by <paramref name="name"/>.</summary>
    public string Settings(string name) => At("data", "app", name + ".json");

    /// <summary>What the web view that draws diagrams keeps while it runs: `tmp` is emptied when the service starts.</summary>
    public string WebView => At("tmp", "webview");

    private string LocalToken => At("data", "secrets", "local-token");

    /// <summary>The local token the service makes when it starts (`Layout::local_token`): sent with every request, it is
    /// what lets the app in as this computer's own program. Read when it is sent: the service makes it on its first
    /// start, which can come after the app's. Null without one yet.</summary>
    public string? Token()
    {
        try
        {
            return File.ReadAllText(LocalToken).Trim() is { Length: > 0 } token ? token : null;
        }
        catch (Exception e) when (e is IOException or UnauthorizedAccessException)
        {
            return null;
        }
    }
}
