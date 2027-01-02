using System.Diagnostics;
using System.Globalization;
using System.Runtime.InteropServices;
using Janus.Base;
using Janus.Design;
using Janus.Review;
using Janus.Shell;
using Janus.State;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation.Peers;
using Microsoft.UI.Xaml.Automation.Provider;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Input;
using Microsoft.UI.Xaml.Markup;
using Microsoft.UI.Xaml.Media;

namespace Janus.Driver;

/// <summary>
/// What the app costs to use, for `backend/e2e/perf`: put among the driver's sources when two versions are built to be compared (`perf/versions.py`), so both are measured
/// by the same code, and no app a person installs has it.
///
///     smooth &lt;name&gt; &lt;how&gt;      writes &lt;name&gt;.json
///
/// How, as on the Mac (`frontend/macos/perf/Smooth.swift`): `scroll &lt;x,y&gt;` | `down &lt;x,y&gt;` | `floor list` (rows with nothing in them) | `floor page` (one tall thing, which is not made
/// row by row) | `floor panel open|close` | `do &lt;command&gt;` | `press &lt;file&gt;` | `type &lt;letters&gt;` | `hover &lt;x,y&gt; &lt;x,y&gt;` | `watch &lt;seconds&gt;` (the frames of whatever it is at) | `rest &lt;seconds&gt;` (the same with no frame asked
/// for) | `memory`
/// </summary>
public sealed partial class Snapshots
{
    private async Task Measure(AppStores stores, string arg)
    {
        var (name, of) = Cut(arg, ' ');
        var (how, rest) = Cut(of, ' ');
        var smooth = new Smooth(window);
        Write(name, (how, rest) switch
        {
            ("scroll", _) => await smooth.Scroll(smooth.At(rest), back: true),
            ("down", _) => await smooth.Scroll(smooth.At(rest), back: false),
            ("floor", "list") => await Over(new ListView { ItemsSource = Enumerable.Range(0, 4000).ToList(), SelectionMode = ListViewSelectionMode.None, ItemContainerTransitions = [],
                ItemTemplate = (DataTemplate)XamlReader.Load("""<DataTemplate xmlns="http://schemas.microsoft.com/winfx/2006/xaml/presentation"><Border Height="20"/></DataTemplate>""") }, smooth),
            ("floor", "page") => await Over(new ScrollViewer { Content = new Border { Height = 30_000 } }, smooth),
            ("floor", _) => await Panel(smooth, rest == "panel open"),
            ("do", _) => await smooth.Do(() => Run(rest)),
            ("press", _) => await smooth.Do(() => smooth.Press(rest)),
            ("hover", _) when Cut(rest, ' ') is var (from, to) => await smooth.Hover(from, to),
            ("type", _) => await smooth.Do(() => OneByOne(rest)),
            ("watch", _) => await smooth.Watch(double.Parse(rest, CultureInfo.InvariantCulture)),
            ("rest", _) => await Smooth.Rest(double.Parse(rest, CultureInfo.InvariantCulture)),
            ("memory", _) => Json.Of(("memory", Math.Round(Process.GetCurrentProcess().PrivateMemorySize64 / 1048576.0, 1))),
            _ => throw new InvalidOperationException($"no way to measure 「{how}」"),
        });
    }

    private async Task OneByOne(string letters)
    {
        Composing().Focus(FocusState.Keyboard);
        foreach (var letter in letters)
        {
            await Hand.Type(window, letter.ToString());
            await Task.Delay(30);
        }
    }

    /// <summary>From the app's start until it shows what the service has and is at rest, into `started.json`; `ready` and `settled` are since the process was made.</summary>
    private async Task TimeStart()
    {
        var made = Process.GetCurrentProcess().StartTime;
        while (window.Page.XamlRoot is null || model.Stores?.Root.Setup?.Agents.Count is not > 0) await Task.Delay(5);
        var ready = (DateTime.Now - made).TotalMilliseconds;
        var from = DateTime.Now;
        var measured = await new Smooth(window).Do(() => Task.CompletedTask);
        Write("started", measured.With("ready", ready).With("settled", (from - made).TotalMilliseconds + (measured["took"].Double ?? 0)).With("process", Smooth.Used()));
    }

    /// <summary><paramref name="list"/> over the page, scrolled: the least such a thing costs.</summary>
    private async Task<Json> Over(Control list, Smooth smooth)
    {
        list.Background = Theme.Pane;
        var page = (Grid)window.Page;
        Grid.SetRow(list, 1);
        page.Children.Add(list);
        try
        {
            await Task.Delay(500);
            return await smooth.Scroll(list as ScrollViewer ?? Smooth.Inside(list), back: true);
        }
        finally { page.Children.Remove(list); }
    }

    /// <summary>A page of nothing with a panel of nothing beside it: what opening and closing one costs at least.</summary>
    private async Task<Json> Panel(Smooth smooth, bool open)
    {
        var page = (Grid)window.Page;
        var (over, panel) = (new Grid { Background = Theme.Pane }, new Border { Background = Theme.Pane });
        over.ColumnDefinitions.Add(new());
        over.ColumnDefinitions.Add(new() { Width = GridLength.Auto });
        over.Children.Add(new Border());
        Grid.SetColumn(panel, 1);
        panel.Width = 480;
        if (!open) over.Children.Add(panel);
        Grid.SetRow(over, 1);
        page.Children.Add(over);
        try
        {
            await Task.Delay(500);
            return await smooth.Do(() =>
            {
                if (open) over.Children.Add(panel); else over.Children.Remove(panel);
                return Task.CompletedTask;
            });
        }
        finally { page.Children.Remove(over); }
    }
}

/// <summary>What the page's frames cost: the window's thread for each, and over them all this process and `dwm`, which puts the picture on the screen. Time is the processor's, told
/// from the cycles Windows counts for a thread: its clock for a thread's time moves in steps of 15 ms.</summary>
internal sealed partial class Smooth(MainWindow window)
{
    private const double Step = 120;
    private const int Frames = 60, Still = 10;
    private const double Busy = 1;

    private readonly List<(long At, ulong Cycles)> frames = [];

    /// <summary><paramref name="list"/> from its top on, as far in each frame, and back up where it ends when it goes <paramref name="back"/>.</summary>
    public async Task<Json> Scroll(ScrollViewer list, bool back)
    {
        list.ChangeView(null, 0, null, disableAnimation: true);
        await Quiet();
        var moved = 0.0;
        var last = list.VerticalOffset;
        var measured = await Measure(frame =>
        {
            moved += Math.Abs(list.VerticalOffset - last);
            last = list.VerticalOffset;
            if (frame >= Frames) return false;
            var (all, at) = (list.ScrollableHeight, (frame + 1) * Step);
            list.ChangeView(null, !back || all <= 0 ? at : all - Math.Abs(all - at % (2 * all)), null, disableAnimation: true);
            return true;
        });
        return measured.With("moved", moved).With("height", list.ScrollableHeight);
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
            if (doing.IsFaulted) doing.GetAwaiter().GetResult();
            still = doing.IsCompleted && Work(frames.Count - 1) < Busy ? still + 1 : 0;
            return still < Still && Stopwatch.GetElapsedTime(began).TotalSeconds < 10;
        });
    }

    /// <summary>The pointer from one place of the page to another, a step to a frame.</summary>
    public async Task<Json> Hover(string from, string to)
    {
        var (began, ended) = (Place(from), Place(to));
        var heard = 0;
        PointerEventHandler listener = (_, _) => heard++;
        Point(began);
        await Quiet();
        window.Page.AddHandler(UIElement.PointerMovedEvent, listener, handledEventsToo: true);
        try
        {
            var still = 0;
            var measured = await Measure(frame =>
            {
                var part = Math.Min(1.0, (frame + 1) / (double)Frames);
                if (frame < Frames) Point(new(began.X + (ended.X - began.X) * part, began.Y + (ended.Y - began.Y) * part));
                still = frame >= Frames && Work(frames.Count - 1) < Busy ? still + 1 : 0;
                return still < Still && frame < 600;
            });
            return heard > 0 ? measured.With("heard", heard) : Json.Of(("missing", "the window is not told that the pointer moves"));
        }
        finally { window.Page.RemoveHandler(UIElement.PointerMovedEvent, listener); }
    }

    /// <summary>Moved as the mouse itself moves it: a page need not hear of a pointer put elsewhere with `SetCursorPos`.</summary>
    private void Point(Windows.Foundation.Point at)
    {
        const uint move = 0x0001, absolute = 0x8000;
        var scale = window.Page.XamlRoot.RasterizationScale;
        var p = new Pixel { X = (int)(at.X * scale), Y = (int)(at.Y * scale) };
        ClientToScreen(WinRT.Interop.WindowNative.GetWindowHandle(window), ref p);
        // In parts of 65536 of the main screen, rounded up to come out at the same pixel.
        static int Part(int at, int size) => (int)Math.Ceiling(at * 65536.0 / size);
        Moved[] moved = [new() { Dx = Part(p.X, GetSystemMetrics(0)), Dy = Part(p.Y, GetSystemMetrics(1)), Flags = move | absolute }];
        _ = SendInput(1, moved, Marshal.SizeOf<Moved>());
    }

    /// <summary>The line of a changed file, pressed: it folds, or opens.</summary>
    public Task Press(string file)
    {
        foreach (var list in Inside<ListView>(window.Page))
        {
            if (list.Items.OfType<DiffRow.File>().FirstOrDefault(f => f.Path == file) is not { } row) continue;
            var peer = ((ItemsControlAutomationPeer)FrameworkElementAutomationPeer.CreatePeerForElement(list)).CreateItemAutomationPeer(row);
            (peer.GetPattern(PatternInterface.Invoke) as IInvokeProvider ?? throw new InvalidOperationException($"「{file}」 cannot be pressed")).Invoke();
            return Task.CompletedTask;
        }
        throw new InvalidOperationException($"no changed file 「{file}」 on screen");
    }

    public Task<Json> Watch(double seconds)
    {
        var began = Stopwatch.GetTimestamp();
        return Measure(_ => Stopwatch.GetElapsedTime(began).TotalSeconds < seconds);
    }

    /// <summary>What this process and `dwm` use in a second while nobody does anything.</summary>
    public static async Task<Json> Rest(double seconds)
    {
        var (own, compositor) = Spent();
        await Task.Delay(TimeSpan.FromSeconds(seconds));
        var (ownAfter, compositorAfter) = Spent();
        return Json.Of(("idle", (ownAfter - own) / PerMs / seconds), ("dwm", (compositorAfter - compositor) / PerMs / seconds));
    }

    /// <summary>The milliseconds of a processor this process has used so far.</summary>
    public static double Used() => Spent().Own / PerMs;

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

    /// <summary>What scrolls at `x,y` of the page, from its right or bottom edge when negative: the nearest to the person.</summary>
    public ScrollViewer At(string place)
    {
        var page = window.Page;
        return VisualTreeHelper.FindElementsInHostCoordinates(Place(place), page.XamlRoot.Content, includeAllElements: true).SelectMany(Above).OfType<ScrollViewer>().FirstOrDefault(s => s.ScrollableHeight > 0)
            ?? throw new InvalidOperationException($"nothing scrolls at {place} of the window");
    }

    /// <summary>`x,y` of the page, from its right or bottom edge when negative, in the window.</summary>
    private Windows.Foundation.Point Place(string place)
    {
        var page = window.Page;
        var p = place.Split(',').Select(n => double.Parse(n, CultureInfo.InvariantCulture)).ToArray();
        return page.TransformToVisual(null).TransformPoint(new(p[0] < 0 ? page.ActualWidth + p[0] : p[0], p[1] < 0 ? page.ActualHeight + p[1] : p[1]));
    }

    private static IEnumerable<T> Inside<T>(DependencyObject of) where T : class => Enumerable.Range(0, VisualTreeHelper.GetChildrenCount(of)).Select(n => VisualTreeHelper.GetChild(of, n))
        .SelectMany(c => Inside<T>(c).Concat(c is T one ? [one] : []));

    /// <summary>What scrolls in <paramref name="of"/>.</summary>
    public static ScrollViewer Inside(DependencyObject of) => Enumerable.Range(0, VisualTreeHelper.GetChildrenCount(of)).Select(n => VisualTreeHelper.GetChild(of, n)).Select(c => c as ScrollViewer ?? Inside(c)).First();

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

    private static byte[] processList = new byte[1 << 20];

    /// <summary>The cycles of this process and of all `dwm` so far. They come from the list of processes: `dwm` is another account's and cannot be opened.
    /// They are read into the same place each time: a new one of this size has the collector stop the app in the middle of what is measured.</summary>
    private static unsafe (ulong Own, ulong Compositor) Spent()
    {
        const int processes = 5, tooSmall = unchecked((int)0xC0000004);
        while (true)
        {
            fixed (byte* start = processList)
            {
                var status = NtQuerySystemInformation(processes, start, processList.Length, out _);
                if (status == tooSmall) { processList = new byte[processList.Length * 2]; continue; }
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

    [StructLayout(LayoutKind.Sequential)]
    private struct Pixel { public int X, Y; }

    /// <summary>INPUT of a 64-bit Windows, with a mouse in it.</summary>
    [StructLayout(LayoutKind.Explicit, Size = 40)]
    private struct Moved
    {
        [FieldOffset(8)] public int Dx;
        [FieldOffset(12)] public int Dy;
        [FieldOffset(20)] public uint Flags;
    }

    [LibraryImport("user32")]
    private static partial uint SendInput(uint count, Moved[] inputs, int size);
    [LibraryImport("user32")]
    [return: MarshalAs(UnmanagedType.Bool)]
    private static partial bool ClientToScreen(nint window, ref Pixel at);
    [LibraryImport("user32")]
    private static partial int GetSystemMetrics(int what);
    [LibraryImport("kernel32")]
    private static partial nint GetCurrentThread();
    [LibraryImport("kernel32")]
    [return: MarshalAs(UnmanagedType.Bool)]
    private static partial bool QueryThreadCycleTime(nint thread, out ulong cycles);
    [LibraryImport("ntdll")]
    private static unsafe partial int NtQuerySystemInformation(int what, byte* into, int size, out int needed);
}
