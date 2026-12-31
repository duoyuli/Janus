using Janus.Base;
using Janus.Platform;
using Janus.Wire;

namespace Janus.State;

/// <summary>Settings › 通用: what of the preferences is not the window's own look: the time zone, the send key, opening with Windows, and other devices.</summary>
public sealed class PreferencesStore(AppStore root) : Observable, IStreamListener
{
    /// <summary>The time zone Janus keeps time in (`GET /api/time-zone`): the one chosen, the system's, and those there are.</summary>
    public Json? TimeZone { get; private set => Set(ref field, value); }

    public Task LoadTimeZone() => root.Read("time-zone", "/api/time-zone", L.Text("读取时区失败"), j =>
    {
        TimeZone = j;
        KeepTime();
    });

    /// <summary>The window is back in front: the system may be in another zone by now, as on a journey.</summary>
    public void LookAtSystemZone()
    {
        TimeZoneInfo.ClearCachedData();
        KeepTime();
    }

    /// <summary>Write the app's own times in the zone Janus keeps. Following the system it is asked here: the service notices a change of it only some minutes later.</summary>
    private void KeepTime()
    {
        if (TimeZone is not { } tz) return;
        var chosen = tz["zone"].Str.Length > 0 && TimeZoneInfo.TryFindSystemTimeZoneById(tz["using"].Str, out var found) ? found : TimeZoneInfo.Local;
        if (Format.KeepTimeIn(chosen)) root.TimesChanged();
    }

    /// <summary>Choose a zone; "" follows the system. The stream then has everything with times in it read again.</summary>
    public Task SetTimeZone(string zone) => root.Mutate(a => a.Put("/api/time-zone", Json.Of(("zone", zone))), L.Text("改时区失败"), LoadTimeZone);

    /// <summary>The zone in words.</summary>
    public string TimeZoneShown => TimeZone is not { } tz ? "" : tz["zone"].Str is not { Length: > 0 } id ? tz["system"].Str
        : tz["zones"].Array.FirstOrDefault(z => z["id"].Str == id)?["label"].Str ?? id;

    /// <summary>The zones whose label holds what was typed, case and `_` aside.</summary>
    public static IEnumerable<Json> Matching(IEnumerable<Json> zones, string typed)
    {
        static string Plain(string s) => s.Replace('_', ' ');
        var words = Plain(typed.Trim());
        return zones.Where(z => Plain(z["label"].Str).Contains(words, StringComparison.OrdinalIgnoreCase));
    }

    /// <summary>Which key sends what is typed in a composer.</summary>
    public SendKey SendKey
    {
        get => root.Services.SendKey;
        set
        {
            root.Services.SendKey = value;
            Tell(nameof(SendKey));
        }
    }

    /// <summary>Whether other devices may open the Artifact pages, and what the server says of it (`GET /api/other-devices`); null where Janus does not do that on this system.</summary>
    public Json? OtherDevices { get; private set => Set(ref field, value); }

    public Task LoadOtherDevices() => !root.Has("otherDevices") ? Task.CompletedTask : root.Read("other-devices", "/api/other-devices", L.Text("读取设置失败"), j => OtherDevices = j);

    /// <summary>Whether it was kept.</summary>
    public async Task<bool> SetOtherDevices(bool on) => await root.Mutate(a => a.Put("/api/other-devices", Json.Of(("enabled", on))), L.Text("改这项设置失败"), LoadOtherDevices) is not null;

    /// <summary>Whether Windows opens Janus when the person signs in; null where it cannot (an app run from source).</summary>
    public Startup? AtLogin { get; private set => Set(ref field, value); } = root.Services.Startup?.Now;

    /// <summary>Read afresh whenever it is looked at: Windows' own settings change it too.</summary>
    public void LoadAtLogin() => AtLogin = root.Services.Startup?.Now;

    /// <summary>Turn it on or off; whether it was. When Windows refuses, it stays as Windows says.</summary>
    public bool OpenAtLogin(bool on)
    {
        var done = false;
        try
        {
            root.Services.Startup?.Set(on);
            done = true;
        }
        catch (Exception e) when (e is IOException or UnauthorizedAccessException or System.Security.SecurityException) { root.Fail(e, L.Text("没能设好开机时打开")); }
        LoadAtLogin();
        return done;
    }

    public Task Heard(IReadOnlyList<StreamNotice> notices) => notices.Any(n => n is StreamNotice.Thing { What: StreamNotice.Things.TimeZone }) ? LoadTimeZone() : Task.CompletedTask;

    public async Task ReadAll()
    {
        await LoadTimeZone();
        if (OtherDevices is not null) await LoadOtherDevices();
    }
}
