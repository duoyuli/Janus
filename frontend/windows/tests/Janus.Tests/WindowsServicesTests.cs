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

    private static Dictionary<string, string> Env() =>
        Environment.GetEnvironmentVariables().Cast<System.Collections.DictionaryEntry>().ToDictionary(v => (string)v.Key, v => (string)v.Value!, StringComparer.OrdinalIgnoreCase);
}
