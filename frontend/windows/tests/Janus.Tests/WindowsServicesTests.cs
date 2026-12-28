using System.Net;
using System.Net.Sockets;
using System.Runtime.Versioning;
using Janus.Platform;

namespace Janus.Tests;

/// <summary>What only Windows can answer. On another system they are left out, and say so.</summary>
[SupportedOSPlatform("windows")]
public sealed class WindowsServicesTests
{
    public WindowsServicesTests() => Assert.SkipUnless(OperatingSystem.IsWindows(), "Windows only");

    private static readonly string Cmd = Path.Combine(Environment.SystemDirectory, "cmd.exe");

    [Fact]
    public async Task A_program_writes_to_the_end_of_the_log_and_its_end_is_heard()
    {
        using var scratch = new Scratch();
        var log = Path.Combine(scratch.Path, "日志", "out.log");
        Directory.CreateDirectory(Path.GetDirectoryName(log)!);
        File.WriteAllText(log, "before\n");
        // What cmd.exe itself says as it starts, and that it ends on the empty input.
        var running = new WindowsServices().Start(Cmd, Env(), log);
        Assert.Equal(0, await running.Ending.WaitAsync(TimeSpan.FromSeconds(20), TestContext.Current.CancellationToken));
        Assert.True(running.Ended);
        var said = await File.ReadAllTextAsync(log, TestContext.Current.CancellationToken);
        Assert.StartsWith("before\n", said, StringComparison.Ordinal);
        Assert.Contains("Microsoft Windows", said, StringComparison.Ordinal);
    }

    [Fact]
    public async Task A_lock_is_seen_while_it_is_held_and_its_holder_named()
    {
        using var scratch = new Scratch();
        var file = Path.Combine(scratch.Path, "janus.pid");
        var services = new WindowsServices();
        Assert.Null(services.LockHolder(file));
        await File.WriteAllTextAsync(file, "4242", TestContext.Current.CancellationToken);
        Assert.Null(services.LockHolder(file));
        using (var held = new FileStream(file, FileMode.Open, FileAccess.ReadWrite, FileShare.ReadWrite))
        {
            held.Lock(1L << 32, 1);
            Assert.Equal(4242, services.LockHolder(file));
        }
        Assert.Null(services.LockHolder(file));
    }

    [Fact]
    public void A_taken_port_is_not_free()
    {
        using var taken = new TcpListener(IPAddress.Loopback, 0);
        taken.Start();
        var services = new WindowsServices();
        Assert.Null(services.Free(IPAddress.Loopback, ((IPEndPoint)taken.LocalEndpoint).Port));
        Assert.NotNull(services.Free(IPAddress.Loopback, 0));
    }

    [Fact]
    public void Opening_with_windows_is_one_value_of_its_own_and_turned_off_in_windows_it_stays_off()
    {
        // The test's own keys: what Windows opens on this machine is not touched.
        var root = $@"Software\JanusTests\{Guid.NewGuid():N}";
        try
        {
            var startup = new WindowsStartup(@"C:\Program Files\Janus\Janus.exe", root);
            using var run = Microsoft.Win32.Registry.CurrentUser.CreateSubKey($@"{root}\Run");
            run.SetValue("Other", "other.exe");
            Assert.Equal(Startup.Off, startup.Now);
            startup.Set(true);
            Assert.Equal((Startup.On, "\"C:\\Program Files\\Janus\\Janus.exe\""), (startup.Now, run.GetValue("Janus")));
            using (var approved = Microsoft.Win32.Registry.CurrentUser.CreateSubKey($@"{root}\Explorer\StartupApproved\Run"))
                approved.SetValue("Janus", new byte[] { 3, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0 });
            startup.Set(true);
            Assert.Equal(Startup.Blocked, startup.Now);
            startup.Set(false);
            Assert.Equal((Startup.Off, "Other"), (startup.Now, Assert.Single(run.GetValueNames())));
            // Another copy of Janus wrote it.
            run.SetValue("Janus", "\"D:\\Janus.exe\"");
            Assert.Equal(Startup.Off, startup.Now);
        }
        finally
        {
            Microsoft.Win32.Registry.CurrentUser.DeleteSubKeyTree(root, throwOnMissingSubKey: false);
        }
    }

    [Fact]
    public void The_name_on_notifications_is_one_key_that_says_whose_it_is()
    {
        var root = $@"Software\JanusTests\{Guid.NewGuid():N}";
        try
        {
            var mine = new NotificationId(@"C:\Janus\Janus.exe", root);
            Assert.True(mine.Register());
            Assert.True(mine.Register());
            using (var key = Microsoft.Win32.Registry.CurrentUser.OpenSubKey($@"{root}\velopack.Janus"))
                Assert.Equal(("Janus", @"C:\Janus\Janus.exe", @"C:\Janus\icon.png"), (key!.GetValue("DisplayName"), key.GetValue("Program"), key.GetValue("IconUri")));
        }
        finally
        {
            Microsoft.Win32.Registry.CurrentUser.DeleteSubKeyTree(root, throwOnMissingSubKey: false);
        }
    }

    [Fact]
    public void A_process_is_found_again_by_its_pid_and_when_it_began()
    {
        using var scratch = new Scratch();
        var services = new WindowsServices();
        var started = services.Start(Path.Combine(Environment.SystemDirectory, "PING.EXE"), Env(), Path.Combine(scratch.Path, "log"));
        Assert.Null(services.Find(Environment.ProcessId, 1));
        started.End();
        Assert.True(started.Since > 0);
        Assert.Null(services.Find(started.Pid, started.Since));
        using var me = System.Diagnostics.Process.GetCurrentProcess();
        Assert.Equal(Environment.ProcessId, services.Find(Environment.ProcessId, me.StartTime.ToFileTimeUtc())?.Pid);
    }

    [Fact]
    public async Task A_second_janus_of_a_home_calls_the_first_and_one_of_another_home_does_not()
    {
        using var scratch = new Scratch();
        // What follows the call is not done within it: letting the claim go waits for the call to end.
        var called = new TaskCompletionSource(TaskCreationOptions.RunContinuationsAsynchronously);
        using (var first = OnlyOne.Claim(scratch.Path))
        {
            Assert.NotNull(first);
            using (var other = OnlyOne.Claim(scratch.Path + "-other")) Assert.NotNull(other);
            Assert.Null(OnlyOne.Claim(scratch.Path.ToUpperInvariant() + Path.DirectorySeparatorChar));
            first.Listen(() => called.TrySetResult());
            await called.Task.WaitAsync(TimeSpan.FromSeconds(10), TestContext.Current.CancellationToken);
        }
        using var next = OnlyOne.Claim(scratch.Path);
        Assert.NotNull(next);
    }

    private static Dictionary<string, string> Env() =>
        Environment.GetEnvironmentVariables().Cast<System.Collections.DictionaryEntry>().ToDictionary(v => (string)v.Key, v => (string)v.Value!, StringComparer.OrdinalIgnoreCase);
}
