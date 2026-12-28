using System.Diagnostics;
using System.Runtime.Versioning;
using Microsoft.Win32;

namespace Janus.Platform;

/// <summary>The one value named Janus among the programs Windows starts at this person's sign-in (`HKCU\…\Run`), as other apps have theirs. Whether it is on is read from Windows each time and
/// kept nowhere else; a person who turned it off in Windows' settings is not overruled.</summary>
/// <param name="program">The app's own program.</param>
/// <param name="root">Where the keys are; a test has its own.</param>
// @project-doc docs/decisions/20261223-mac_app.md#open_at_login
[SupportedOSPlatform("windows")]
public sealed class WindowsStartup(string program, string root = @"Software\Microsoft\Windows\CurrentVersion") : IStartup
{
    private const string Name = "Janus";

    /// <summary>Quoted: the folder may have a space in it.</summary>
    private string Command => $"\"{program}\"";

    public Startup Now
    {
        get
        {
            using var run = Registry.CurrentUser.OpenSubKey($@"{root}\Run");
            // Another copy's is not this app's.
            if (run?.GetValue(Name) is not string there || !there.Equals(Command, StringComparison.OrdinalIgnoreCase)) return Startup.Off;
            using var approved = Registry.CurrentUser.OpenSubKey($@"{root}\Explorer\StartupApproved\Run");
            // Windows' settings note here what they turned off: an odd first byte.
            return approved?.GetValue(Name) is byte[] { Length: > 0 } said && (said[0] & 1) == 1 ? Startup.Blocked : Startup.On;
        }
    }

    public void Set(bool on)
    {
        using var run = Registry.CurrentUser.CreateSubKey($@"{root}\Run");
        if (on) run.SetValue(Name, Command, RegistryValueKind.String);
        else run.DeleteValue(Name, throwOnMissingValue: false);
    }

    public void OpenSettings()
    {
        using var _ = Process.Start(new ProcessStartInfo("ms-settings:startupapps") { UseShellExecute = true });
    }
}
