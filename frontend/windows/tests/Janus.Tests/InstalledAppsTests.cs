using System.Runtime.Versioning;
using Janus.Platform;
using Microsoft.Win32;

namespace Janus.Tests;

/// <summary>On Windows alone; on another system they are left out, and say so.</summary>
[SupportedOSPlatform("windows")]
public sealed class InstalledAppsTests : IDisposable
{
    private readonly string entry = $@"Software\Janus tests\{Guid.NewGuid():N}";

    public InstalledAppsTests() => Assert.SkipUnless(OperatingSystem.IsWindows(), "Windows only");

    [Fact]
    public void Only_the_app_that_is_installed_there_says_its_version()
    {
        using var scratch = new Scratch();
        InstalledApps.SayVersion("2026.12.07.3", scratch.Path, entry);
        Assert.Null(Registry.CurrentUser.OpenSubKey(entry));

        using var key = Registry.CurrentUser.CreateSubKey(entry);
        key.SetValue("InstallLocation", scratch.Path);
        key.SetValue("DisplayVersion", "2026.1207.3");
        InstalledApps.SayVersion("2026.12.07.3", Path.Combine(scratch.Path, "elsewhere"), entry);
        Assert.Equal("2026.1207.3", key.GetValue("DisplayVersion"));
        InstalledApps.SayVersion("2026.12.07.3", Path.Combine(scratch.Path, "current") + Path.DirectorySeparatorChar, entry);
        Assert.Equal("2026.12.07.3", key.GetValue("DisplayVersion"));
    }

    [Fact]
    public void Uninstalling_ends_opening_at_login_for_this_copy_alone()
    {
        using var scratch = new Scratch();
        var (program, run, allowed) = (Path.Combine(scratch.Path, "current", "Janus.exe"), entry + @"\Run", entry + @"\Allowed");
        using var opens = Registry.CurrentUser.CreateSubKey(run);
        using var may = Registry.CurrentUser.CreateSubKey(allowed);
        opens.SetValue("Janus", $"\"{Path.Combine(scratch.Path, "elsewhere", "Janus.exe")}\"");
        may.SetValue("Janus", 2);
        InstalledApps.ForgetLogin(program, run, allowed);
        Assert.NotNull(opens.GetValue("Janus"));
        Assert.NotNull(may.GetValue("Janus"));
        opens.SetValue("Janus", $"\"{program}\"");
        opens.SetValue("Other", "stays");
        InstalledApps.ForgetLogin(program, run, allowed);
        Assert.Null(opens.GetValue("Janus"));
        Assert.Null(may.GetValue("Janus"));
        Assert.Equal("stays", opens.GetValue("Other"));
    }

    [Fact]
    public void Uninstalling_ends_the_name_for_notifications_of_this_copy_alone()
    {
        using var scratch = new Scratch();
        var program = Path.Combine(scratch.Path, "current", "Janus.exe");
        var (classes, windows) = (entry + @"\Classes", entry + @"\Windows");
        string[] all = [$@"{classes}\{NotificationId.Name}", $@"{windows}\Notifications\Settings\{NotificationId.Name}", $@"{windows}\PushNotifications\Backup\{NotificationId.Name}"];
        foreach (var at in all) Registry.CurrentUser.CreateSubKey(at).Dispose();
        Registry.CurrentUser.CreateSubKey($@"{windows}\Notifications\Settings\Other").Dispose();
        bool There(string at)
        {
            using var key = Registry.CurrentUser.OpenSubKey(at);
            return key is not null;
        }
        // One that does not say whose it is stays too.
        InstalledApps.ForgetNotifications(program, classes, windows);
        Assert.All(all, at => Assert.True(There(at)));
        using (var key = Registry.CurrentUser.CreateSubKey(all[0])) key.SetValue("Program", Path.Combine(scratch.Path, "elsewhere", "Janus.exe"));
        InstalledApps.ForgetNotifications(program, classes, windows);
        Assert.All(all, at => Assert.True(There(at)));
        using (var key = Registry.CurrentUser.CreateSubKey(all[0])) key.SetValue("Program", program);
        InstalledApps.ForgetNotifications(program, classes, windows);
        Assert.All(all, at => Assert.False(There(at)));
        Assert.True(There($@"{windows}\Notifications\Settings\Other"));
    }

    public void Dispose()
    {
        if (OperatingSystem.IsWindows()) Registry.CurrentUser.DeleteSubKeyTree(entry, throwOnMissingSubKey: false);
    }
}
