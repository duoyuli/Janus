using Janus.Platform;
using Janus.Wire;

namespace Janus.State;

/// <summary>System notifications for what newly waits on the person, unless the window is in front showing that very record. What already waited when the app started is not announced;
/// a notification is taken back once its alert is handled on any client or its record is shown in front. One for the app's life: a service that comes back has nothing announced again.</summary>
public sealed class Notifier
{
    private readonly INotifications? system;
    /// <summary>Keys seen so far; null until the first look, which only takes note.</summary>
    private HashSet<string>? seen;
    /// <summary>What was posted and still stands.</summary>
    private readonly Dictionary<string, Alert> posted = [];

    /// <param name="system">Null where none can be posted, as for an app run from source.</param>
    public Notifier(INotifications? system = null)
    {
        this.system = system;
        if (system is null) return;
        system.Clicked += key =>
        {
            // Windows takes one that was clicked away itself.
            if (posted.Remove(key, out var alert)) Opened?.Invoke(alert);
        };
    }

    /// <summary>The person clicked one: the window comes to the front with its record.</summary>
    public event Action<Alert>? Opened;

    /// <summary>The alerts as they stand now: the new ones are posted, the ones gone taken back.</summary>
    /// <param name="before">The record the person has before them, if one: they need no telling.</param>
    public void Update(IReadOnlyList<Alert> alerts, string? before)
    {
        var known = seen;
        seen = [.. alerts.Select(a => a.Key)];
        TakeBack(a => !seen.Contains(a.Key));
        if (known is null || system is null) return;
        foreach (var alert in alerts.Where(a => !known.Contains(a.Key) && a.Record != before))
        {
            posted[alert.Key] = alert;
            system.Post(alert.Key, alert.Title, alert.Text);
        }
    }

    /// <summary>Record <paramref name="id"/> is before the person now: what was posted for it is seen.</summary>
    public void LookedAt(string id) => TakeBack(a => a.Record == id);

    /// <summary>The app ends: a click on one left behind would find nobody.</summary>
    public void Close() => TakeBack(_ => true);

    private void TakeBack(Func<Alert, bool> gone)
    {
        foreach (var alert in posted.Values.Where(gone).ToArray())
        {
            posted.Remove(alert.Key);
            system?.TakeBack(alert.Key);
        }
    }
}
