using Janus.Base;
using Janus.State;
using Janus.Wire;

namespace Janus.Driver;

/// <summary>Settings › Agent, 通用 and 关于 as a test drives them, by the Mac driver's names.</summary>
public sealed partial class Snapshots
{
    /// <summary>False for a command that is none of these.</summary>
    private static async Task<bool> Agents(AppStores stores, string name, string arg)
    {
        var (root, agents) = (stores.Root, stores.Agents);
        var (first, rest) = Cut(arg, ' ');
        switch (name)
        {
            // `agent-edit <id>`, or `agent-edit new [kind [auth]]`.
            case "agent-edit":
                var (kind, auth) = Cut(rest, ' ');
                root.Show(first == "new" ? new AgentSheet(null, kind.Length > 0 ? kind : "codex", auth.Length > 0 ? auth : null) : new AgentSheet(arg));
                break;
            case "agent-login": await agents.Login(arg); break;
            case "agent-login-cancel": await agents.CancelLogin(arg); break;
            // The entry of a runtime's version menu that does this: `runtime-menu claude reinstall`.
            case "runtime-menu":
                if (agents.Runtime(first)?["line"]["menu"].Array.FirstOrDefault(i => i["action"].Str == rest) is not { } item) return false;
                await agents.Choose(first, item);
                break;
            case "host-hide": await (rest == "on" ? stores.HostEnv.Hide([first]) : stores.HostEnv.Show(first)); break;
            case "host-defaults": await stores.HostEnv.Defaults(); break;
            case "host-try": await stores.HostEnv.Try(arg); break;
            case "time-zone": await stores.Preferences.SetTimeZone(arg); break;
            case "other-devices": await stores.Preferences.SetOtherDevices(arg == "on"); break;
            case "launch-at-login": stores.Preferences.OpenAtLogin(arg != "off"); break;
            default: return false;
        }
        return true;
    }

    private static Json Runtimes(AgentsStore agents) => Json.List((agents.Runtimes.Value?["runtimes"].Array ?? []).Select(r => Json.Of(("id", r["id"]), ("current", r["current"]),
        ("versions", Json.List(r["versions"].Array.Select(v => v["version"]))), ("pinned", r["pinned"]), ("latest", r["latest"]), ("job", r["job"]), ("state", r.State(agents.SeenUpdates)),
        ("menuShown", r["line"]["menu"].Array.Count > 0), ("menu", Strings(r["line"]["menu"].Array.Select(i => i["action"].Named(RuntimeAction.Install) switch
        {
            RuntimeAction.Use => $"switch:{i["version"].Str}",
            RuntimeAction.Reinstall => $"reinstall:{i["version"].Str}",
            _ => $"resume:{r["latest"].Str}",
        }))), ("reason", r["job"]["detail"]), ("recent", r["line"]["notes"]))));

    private static Json Logins(Setup setup) => Json.List(setup.Agents.Where(a => !a["loginLine"].IsNull).Select(a => Json.Of(("id", a["id"]), ("pill", a["pill"]["text"]), ("note", a["phaseNote"]),
        ("ended", a["loginNote"]), ("page", a["loginLink"]), ("menu", a["loginLine"]["menu"]), ("line", a["loginLine"]["text"]))));

    private static Json HostEnv(HostEnvStore store) => store.Now.Value is not { } env ? Json.Null : Json.Of(("hidden", Strings(store.Hidden)), ("defaults", env["defaults"]), ("janus", env["janus"]));
}
