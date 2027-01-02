using System.Diagnostics;
using System.Runtime.InteropServices;
using Janus.Base;
using Janus.Shell;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Media;

namespace Janus.Driver;

/// <summary>What the page's frames cost: the window's thread for each, and over them all this process and `dwm`, which puts the picture on the screen. Time is the processor's, told
/// from the cycles Windows counts for a thread: its clock for a thread's time moves in steps of 15 ms.</summary>
internal sealed partial class Smooth(MainWindow window)
{
    private const double Step = 120;
    private const int Frames = 60, Still = 10;
    private const double Busy = 1;

    private readonly List<(long At, ulong Cycles)> frames = [];

    /// <summary>The list at <paramref name="across"/> of the window's width goes from its top down, as far in each frame.</summary>
    public async Task<Json> Down(double across)
    {
        var list = At(across);
        list.ChangeView(null, 0, null, disableAnimation: true);
        await Quiet();
        var from = list.VerticalOffset;
        var measured = await Measure(frame =>
        {
            if (frame < Frames) list.ChangeView(null, (frame + 1) * Step, null, disableAnimation: true);
            return frame < Frames;
        });
        return measured.With("moved", list.VerticalOffset - from).With("height", list.ScrollableHeight);
    }

    /// <summary><paramref name="does"/>, until the page is still again.</summary>
    public Task<Json> Do(Func<Task> does)
    {
        var still = 0;
        var began = Stopwatch.GetTimestamp();
        Task? doing = null;
        return Measure(frame =>
        {
            doing ??= does();
            still = doing.IsCompleted && Work(frames.Count - 1) < Busy ? still + 1 : 0;
            return still < Still && Stopwatch.GetElapsedTime(began).TotalSeconds < 10;
        });
    }

    /// <summary>Nothing, for as many frames: what being measured costs.</summary>
    public Task<Json> Idle() => Measure(frame => frame < Frames);

    private async Task Quiet()
    {
        var still = 0;
        await Measure(frame => (still = Work(frames.Count - 1) < Busy ? still + 1 : 0) < Still && frame < 300);
    }

    /// <summary>The milliseconds of the window's thread between frame <paramref name="n"/> and the one before.</summary>
    private double Work(int n) => n < 1 ? double.MaxValue : (frames[n].Cycles - frames[n - 1].Cycles) / PerMs;

    private async Task<Json> Measure(Func<int, bool> each)
    {
        frames.Clear();
        var done = new TaskCompletionSource();
        var (own, compositor) = Spent();
        void Next(object? sender, object e)
        {
            frames.Add((Stopwatch.GetTimestamp(), ThreadCycles()));
            bool more;
            try { more = each(frames.Count - 1); }
            catch (Exception failed)
            {
                CompositionTarget.Rendering -= Next;
                done.SetException(failed);
                return;
            }
            if (more) return;
            CompositionTarget.Rendering -= Next;
            done.SetResult();
        }
        CompositionTarget.Rendering += Next;
        await done.Task;
        var (ownAfter, compositorAfter) = Spent();
        var work = Enumerable.Range(1, frames.Count - 1).Select(Work).ToArray();
        var apart = Enumerable.Range(1, frames.Count - 1).Select(n => Stopwatch.GetElapsedTime(frames[n - 1].At, frames[n].At).TotalMilliseconds).ToArray();
        var period = Of(apart, 0.5);
        // What came after the last frame with work in it was waiting for more.
        var last = Array.FindLastIndex(work, w => w >= Busy);
        return Json.Of(("took", last < 0 ? 0 : Stopwatch.GetElapsedTime(frames[0].At, frames[last + 1].At).TotalMilliseconds), ("cpu", work.Sum()), ("process", (ownAfter - own) / PerMs), ("dwm", (compositorAfter - compositor) / PerMs),
            ("period", period), ("refreshes", work.Length), ("work50", Of(work, 0.5)), ("work95", Of(work, 0.95)), ("workMost", work.Max()), ("dropped", apart.Sum(a => Math.Max(0, Math.Round(a / period) - 1))), ("longest", apart.Max()),
            ("perMs", PerMs));
    }

    private static double Of(double[] of, double part) => of.Order().ElementAt((int)Math.Min(of.Length - 1, of.Length * part));

    /// <summary>What scrolls in the middle of the window's height, the nearest to the person.</summary>
    private ScrollViewer At(double across)
    {
        var page = window.Page;
        var at = page.TransformToVisual(null).TransformPoint(new(page.ActualWidth * across, page.ActualHeight / 2));
        return VisualTreeHelper.FindElementsInHostCoordinates(at, page.XamlRoot.Content, includeAllElements: true).SelectMany(Above).OfType<ScrollViewer>().FirstOrDefault(s => s.ScrollableHeight > 0)
            ?? throw new InvalidOperationException($"nothing scrolls at {across} of the window");
    }

    private static IEnumerable<DependencyObject> Above(DependencyObject of)
    {
        for (var at = of; at is not null; at = VisualTreeHelper.GetParent(at)) yield return at;
    }

    /// <summary>How many of its cycles Windows counts in a millisecond, by a thread that does not wait; the most of several tries, as it may be put aside in one.</summary>
    private static readonly double PerMs = Enumerable.Range(0, 10).Max(_ =>
    {
        var (began, from) = (Stopwatch.GetTimestamp(), ThreadCycles());
        while (Stopwatch.GetElapsedTime(began).TotalMilliseconds < 5) { }
        return (ThreadCycles() - from) / Stopwatch.GetElapsedTime(began).TotalMilliseconds;
    });

    private static ulong ThreadCycles() => QueryThreadCycleTime(GetCurrentThread(), out var cycles) ? cycles : throw new InvalidOperationException("Windows counts no cycles of this thread");

    /// <summary>The cycles of this process and of all `dwm` so far. They come from the list of processes: `dwm` is another account's and cannot be opened.</summary>
    private static unsafe (ulong Own, ulong Compositor) Spent()
    {
        const int processes = 5, tooSmall = unchecked((int)0xC0000004);
        var size = 1 << 20;
        while (true)
        {
            var list = new byte[size];
            fixed (byte* start = list)
            {
                var status = NtQuerySystemInformation(processes, start, size, out _);
                if (status == tooSmall) { size *= 2; continue; }
                if (status != 0) throw new InvalidOperationException($"no list of processes ({status:x})");
                ulong own = 0, compositor = 0;
                for (var at = start; ; at += *(uint*)at)
                {
                    // SYSTEM_PROCESS_INFORMATION of a 64-bit Windows: CycleTime, ImageName, UniqueProcessId.
                    var cycles = *(ulong*)(at + 24);
                    var name = new ReadOnlySpan<char>(*(char**)(at + 64), *(ushort*)(at + 56) / 2);
                    if (*(nint*)(at + 80) == Environment.ProcessId) own = cycles;
                    if (name.Equals("dwm.exe", StringComparison.OrdinalIgnoreCase)) compositor += cycles;
                    if (*(uint*)at == 0) return (own, compositor);
                }
            }
        }
    }

    [LibraryImport("kernel32")]
    private static partial nint GetCurrentThread();
    [LibraryImport("kernel32")]
    [return: MarshalAs(UnmanagedType.Bool)]
    private static partial bool QueryThreadCycleTime(nint thread, out ulong cycles);
    [LibraryImport("ntdll")]
    private static unsafe partial int NtQuerySystemInformation(int what, byte* into, int size, out int needed);
}
