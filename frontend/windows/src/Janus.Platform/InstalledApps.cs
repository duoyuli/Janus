using System.Runtime.Versioning;
using Microsoft.Win32;

namespace Janus.Platform;

/// <summary>Janus among the installed apps of Windows' settings. The installer and each update write the version there in the form they need
/// (2026.1207.3); the app, as it opens, puts in the one a person knows it by (2026.12.07.3).</summary>
[SupportedOSPlatform("windows")]
public static partial class InstalledApps
{
    private const string Entry = @"Software\Microsoft\Windows\CurrentVersion\Uninstall\Janus";

    /// <param name="folder">Where this app runs from: only the one that is installed there speaks for the entry, not another copy.</param>
    public static void SayVersion(string version, string folder, string entry = Entry)
    {
        try
        {
            using var key = Registry.CurrentUser.OpenSubKey(entry, writable: true);
            if (key?.GetValue("InstallLocation") is not string { Length: > 0 } root || !Backend.SamePath(Path.Combine(root, "current"), folder)) return;
            if (key.GetValue("DisplayVersion") as string != version) key.SetValue("DisplayVersion", version);
        }
        catch (Exception e) when (e is IOException or UnauthorizedAccessException or System.Security.SecurityException)
        {
            // The list shows the installer's form of it: nothing else depends on it.
        }
    }
}
