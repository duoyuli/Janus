using System.Runtime.InteropServices;
using System.Runtime.Versioning;
using System.Security.Cryptography;
using System.Text;

namespace Janus.Platform;

/// <summary>One Janus at a time for a Janus home: opened again, it brings the one that runs forward and ends. Two would share a service that stops when the first of them quits.
/// Windows lets the claim go with the process, however it ends.</summary>
[SupportedOSPlatform("windows")]
public sealed partial class OnlyOne : IDisposable
{
    private readonly EventWaitHandle called;
    private readonly ManualResetEvent over = new(false);
    private Thread? listening;

    private OnlyOne(EventWaitHandle called) => this.called = called;

    /// <summary>This process's claim on <paramref name="home"/>; null when another has it, which was told to come forward.</summary>
    public static OnlyOne? Claim(string home)
    {
        var name = Convert.ToHexString(SHA256.HashData(Encoding.UTF8.GetBytes(Backend.Plain(home).ToUpperInvariant())))[..32];
        var called = new EventWaitHandle(false, EventResetMode.AutoReset, $@"Local\Janus-{name}", out var first);
        if (first) return new(called);
        // Windows lets only the one the person just opened put a window in front, or whom that one names.
        const int anyone = -1;
        AllowSetForegroundWindow(anyone);
        called.Set();
        called.Dispose();
        return null;
    }

    /// <summary>Does <paramref name="come"/> each time Janus is opened again, on a thread of its own; at once if it was before this. Not the pool's: that holds the event for a while
    /// after it says it let it go, and a Janus opened right then would take the one that ended for running.</summary>
    public void Listen(Action come)
    {
        listening = new(() =>
        {
            while (WaitHandle.WaitAny([called, over]) == 0) come();
        }) { IsBackground = true };
        listening.Start();
    }

    /// <summary>Lets the claim go: once this returns, the next Janus of the home is the first. Not from within what <see cref="Listen"/> does, which it waits for.</summary>
    public void Dispose()
    {
        over.Set();
        listening?.Join();
        called.Dispose();
        over.Dispose();
    }

    [LibraryImport("user32")]
    [return: MarshalAs(UnmanagedType.Bool)]
    private static partial bool AllowSetForegroundWindow(int process);
}
