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

    public void Dispose()
    {
        if (OperatingSystem.IsWindows()) Registry.CurrentUser.DeleteSubKeyTree(entry, throwOnMissingSubKey: false);
    }
}
