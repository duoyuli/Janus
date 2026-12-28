using System.Runtime.Versioning;
using Microsoft.Win32;

namespace Janus.Platform;

/// <summary>Who Janus's notifications are from, as Windows knows it: one key of its own under the person's app identities (`HKCU\Software\Classes\AppUserModelId`). Without a name there Windows
/// shows a notification and tells nobody of a click on it, whatever shortcut the app has.</summary>
/// <param name="program">The app's own program, noted there as it is, without quotes: the uninstaller takes the key away only where it names the app it uninstalls.</param>
/// <param name="root">Where the key is; a test has its own.</param>
// @project-doc docs/decisions/20261223-mac_app.md#windows_notifications
[SupportedOSPlatform("windows")]
public sealed class NotificationId(string program, string root = @"Software\Classes\AppUserModelId")
{
    /// <summary>What Windows knows Janus's notifications by: the name the installer (Velopack) gives the app's process and its shortcut, whose picture is shown then.</summary>
    public const string Name = "velopack.Janus";

    private const string Program = "Program";

    /// <summary>Whether it is there now. The name in Windows' settings and on each notification is `DisplayName`.</summary>
    public bool Register()
    {
        try
        {
            using var key = Registry.CurrentUser.CreateSubKey($@"{root}\{Name}");
            if (key.GetValue("DisplayName") is not "Janus") key.SetValue("DisplayName", "Janus", RegistryValueKind.String);
            if (key.GetValue(Program) is not string there || !Backend.SamePath(there, program)) key.SetValue(Program, program, RegistryValueKind.String);
            return true;
        }
        catch (Exception e) when (e is IOException or UnauthorizedAccessException or System.Security.SecurityException)
        {
            return false;
        }
    }
}
