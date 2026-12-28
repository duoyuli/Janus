using Microsoft.Win32;

namespace Janus.Platform;

public static partial class InstalledApps
{
    private const string AtLogin = @"Software\Microsoft\Windows\CurrentVersion\Run";
    private const string AtLoginAllowed = @"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run";

    /// <summary>The app at <paramref name="program"/> is being uninstalled: it is not opened at login any more. Another copy's entry is left alone.</summary>
    public static void ForgetLogin(string program, string run = AtLogin, string allowed = AtLoginAllowed)
    {
        try
        {
            using var key = Registry.CurrentUser.OpenSubKey(run, writable: true);
            if (key?.GetValue("Janus") is not string line || Program(line) is not { Length: > 0 } opened || !Backend.SamePath(opened, program)) return;
            key.DeleteValue("Janus", throwOnMissingValue: false);
            using var said = Registry.CurrentUser.OpenSubKey(allowed, writable: true);
            said?.DeleteValue("Janus", throwOnMissingValue: false);
        }
        catch (Exception e) when (e is IOException or UnauthorizedAccessException or System.Security.SecurityException or ArgumentException)
        {
            // Uninstalling goes on: Windows passes over an entry whose program is gone.
        }
    }

    /// <summary>The app at <paramref name="program"/> is being uninstalled: its name for notifications goes, with what Windows keeps under it. One that is
    /// another copy's, or does not say whose it is, is left alone.</summary>
    public static void ForgetNotifications(string program, string classes = @"Software\Classes\AppUserModelId", string windows = @"Software\Microsoft\Windows\CurrentVersion")
    {
        try
        {
            using (var key = Registry.CurrentUser.OpenSubKey($@"{classes}\{NotificationId.Name}"))
                if (key?.GetValue("Program") is not string { Length: > 0 } there || !Backend.SamePath(there, program)) return;
            foreach (var at in (string[])[classes, $@"{windows}\Notifications\Settings", $@"{windows}\PushNotifications\Backup"])
                Registry.CurrentUser.DeleteSubKeyTree($@"{at}\{NotificationId.Name}", throwOnMissingSubKey: false);
        }
        catch (Exception e) when (e is IOException or UnauthorizedAccessException or System.Security.SecurityException or ArgumentException)
        {
            // Uninstalling goes on: a name nobody uses shows nowhere.
        }
    }

    /// <summary>The program a command line starts.</summary>
    internal static string Program(string line) => line.StartsWith('"') ? line[1..].Split('"')[0] : line;
}
