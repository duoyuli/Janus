using System.Runtime.InteropServices;
using System.Runtime.InteropServices.WindowsRuntime;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Media.Imaging;
using Windows.Graphics.Imaging;
using Windows.Storage.Streams;

namespace Janus.Driver;

/// <summary>Pictures of the window, whatever is over it.</summary>
internal static partial class Picture
{
    /// <summary>The page as it draws itself.</summary>
    public static async Task Of(FrameworkElement page, string path)
    {
        var target = new RenderTargetBitmap();
        await target.RenderAsync(page);
        await Save(path, target.PixelWidth, target.PixelHeight, (await target.GetPixelsAsync()).ToArray());
    }

    /// <summary>How far apart the lightest and the darkest of what <paramref name="field"/> draws inside its border are, of 255: words nobody can read are close to their ground.</summary>
    public static async Task<int> Contrast(FrameworkElement field)
    {
        var target = new RenderTargetBitmap();
        await target.RenderAsync(field);
        var pixels = (await target.GetPixelsAsync()).ToArray();
        const int border = 4;
        int least = 255, most = 0;
        for (var y = border; y < target.PixelHeight - border; y++)
            for (var x = border; x < target.PixelWidth - border; x++)
            {
                var green = pixels[(y * target.PixelWidth + x) * 4 + 1];
                (least, most) = (Math.Min(least, green), Math.Max(most, green));
            }
        return most - least;
    }

    /// <summary>The window with its title bar and what is open over it, as it prints itself.</summary>
    public static Task OfFrame(Window window, string path) => Drawn(window, path, (handle, dc, _, _) =>
    {
        const uint fullContent = 2;
        PrintWindow(handle, dc, fullContent);
    });

    /// <summary>What the screen shows where the window is: a menu is a window of its own, which no picture of this one has.</summary>
    public static async Task OfScreen(Window window, string path)
    {
        // Where most of it is on the screen, and until what opened has faded in.
        window.AppWindow.Move(new(0, 0));
        await Task.Delay(400);
        await Drawn(window, path, (_, dc, r, screen) =>
        {
            const uint copy = 0x00CC0020;
            BitBlt(dc, 0, 0, r.Right - r.Left, r.Bottom - r.Top, screen, r.Left, r.Top, copy);
        });
    }

    /// <summary>The whole screen, with the taskbar.</summary>
    public static Task OfDesktop(string path) => Drawn(0, new() { Right = GetSystemMetrics(0), Bottom = GetSystemMetrics(1) }, path, (_, dc, r, screen) =>
    {
        const uint copy = 0x00CC0020;
        BitBlt(dc, 0, 0, r.Right, r.Bottom, screen, 0, 0, copy);
    });

    private static Task Drawn(Window window, string path, Action<nint, nint, Rect, nint> draw)
    {
        var handle = WinRT.Interop.WindowNative.GetWindowHandle(window);
        return GetWindowRect(handle, out var r) ? Drawn(handle, r, path, draw) : throw new InvalidOperationException("the window has no frame");
    }

    private static Task Drawn(nint handle, Rect r, string path, Action<nint, nint, Rect, nint> draw)
    {
        int w = r.Right - r.Left, h = r.Bottom - r.Top;
        var screen = GetDC(0);
        var dc = CreateCompatibleDC(screen);
        var bitmap = CreateCompatibleBitmap(screen, w, h);
        var before = SelectObject(dc, bitmap);
        draw(handle, dc, r, screen);
        SelectObject(dc, before);
        var header = new Header { Size = 40, Width = w, Height = -h, Planes = 1, Bits = 32 };
        var pixels = new byte[w * h * 4];
        _ = GetDIBits(dc, bitmap, 0, (uint)h, pixels, ref header, 0);
        for (var i = 3; i < pixels.Length; i += 4) pixels[i] = 255;
        DeleteObject(bitmap);
        DeleteDC(dc);
        _ = ReleaseDC(0, screen);
        return Save(path, w, h, pixels);
    }

    /// <summary>The window that much larger, the screen's size notwithstanding: Windows holds it to that when it says the size is changing.</summary>
    public static void Stretch(Window window, int wider, int taller)
    {
        var handle = WinRT.Interop.WindowNative.GetWindowHandle(window);
        if (!GetWindowRect(handle, out var r)) throw new InvalidOperationException("the window has no frame");
        const uint stay = 0x0002, order = 0x0004, still = 0x0010, unsaid = 0x0400;
        SetWindowPos(handle, 0, 0, 0, r.Right - r.Left + wider, r.Bottom - r.Top + taller, stay | order | still | unsaid);
    }

    private static async Task Save(string path, int w, int h, byte[] pixels)
    {
        using var stream = new InMemoryRandomAccessStream();
        var encoder = await BitmapEncoder.CreateAsync(BitmapEncoder.PngEncoderId, stream);
        encoder.SetPixelData(BitmapPixelFormat.Bgra8, BitmapAlphaMode.Premultiplied, (uint)w, (uint)h, 96, 96, pixels);
        await encoder.FlushAsync();
        stream.Seek(0);
        // Whole or not at all, as the states are.
        using (var file = File.Create(path + ".new")) await stream.AsStreamForRead().CopyToAsync(file);
        File.Move(path + ".new", path, overwrite: true);
    }

    [StructLayout(LayoutKind.Sequential)]
    private struct Rect { public int Left, Top, Right, Bottom; }

    [StructLayout(LayoutKind.Sequential)]
    private struct Header
    {
        public uint Size;
        public int Width, Height;
        public ushort Planes, Bits;
        public uint Compression, ImageSize;
        public int X, Y;
        public uint Used, Important;
    }

    [LibraryImport("user32")]
    [return: MarshalAs(UnmanagedType.Bool)]
    private static partial bool SetWindowPos(nint window, nint after, int x, int y, int width, int height, uint flags);
    [LibraryImport("user32")]
    [return: MarshalAs(UnmanagedType.Bool)]
    private static partial bool GetWindowRect(nint window, out Rect r);
    [LibraryImport("user32")]
    [return: MarshalAs(UnmanagedType.Bool)]
    private static partial bool PrintWindow(nint window, nint dc, uint flags);
    [LibraryImport("user32")]
    private static partial int GetSystemMetrics(int what);
    [LibraryImport("user32")]
    private static partial nint GetDC(nint window);
    [LibraryImport("user32")]
    private static partial int ReleaseDC(nint window, nint dc);
    [LibraryImport("gdi32")]
    [return: MarshalAs(UnmanagedType.Bool)]
    private static partial bool BitBlt(nint into, int x, int y, int width, int height, nint from, int fromX, int fromY, uint how);
    [LibraryImport("gdi32")]
    private static partial nint CreateCompatibleDC(nint dc);
    [LibraryImport("gdi32")]
    private static partial nint CreateCompatibleBitmap(nint dc, int w, int h);
    [LibraryImport("gdi32")]
    private static partial nint SelectObject(nint dc, nint what);
    [LibraryImport("gdi32")]
    [return: MarshalAs(UnmanagedType.Bool)]
    private static partial bool DeleteObject(nint what);
    [LibraryImport("gdi32")]
    [return: MarshalAs(UnmanagedType.Bool)]
    private static partial bool DeleteDC(nint dc);
    [LibraryImport("gdi32")]
    private static partial int GetDIBits(nint dc, nint bitmap, uint start, uint lines, [Out] byte[] bits, ref Header header, uint usage);
}
