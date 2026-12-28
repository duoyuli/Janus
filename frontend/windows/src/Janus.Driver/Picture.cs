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

    /// <summary>The window with its title bar and what is open over it, as it prints itself.</summary>
    public static Task OfFrame(Window window, string path)
    {
        var handle = WinRT.Interop.WindowNative.GetWindowHandle(window);
        if (!GetWindowRect(handle, out var r)) throw new InvalidOperationException("the window has no frame");
        int w = r.Right - r.Left, h = r.Bottom - r.Top;
        var screen = GetDC(0);
        var dc = CreateCompatibleDC(screen);
        var bitmap = CreateCompatibleBitmap(screen, w, h);
        var before = SelectObject(dc, bitmap);
        const uint fullContent = 2;
        PrintWindow(handle, dc, fullContent);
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
    private static partial bool GetWindowRect(nint window, out Rect r);
    [LibraryImport("user32")]
    [return: MarshalAs(UnmanagedType.Bool)]
    private static partial bool PrintWindow(nint window, nint dc, uint flags);
    [LibraryImport("user32")]
    private static partial nint GetDC(nint window);
    [LibraryImport("user32")]
    private static partial int ReleaseDC(nint window, nint dc);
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
