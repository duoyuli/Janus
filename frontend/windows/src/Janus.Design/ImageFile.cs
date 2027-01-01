using System.Runtime.InteropServices;
using Janus.Base;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Controls.Primitives;
using Microsoft.UI.Xaml.Media;
using Microsoft.UI.Xaml.Media.Imaging;
using Windows.ApplicationModel.DataTransfer;
using Windows.Graphics.Imaging;
using Windows.Storage;
using Windows.Storage.Streams;

namespace Janus.Design;

/// <summary>Pictures as files, off the clipboard or dropped, made fit to send; and how they are shown.</summary>
public static class ImageFile
{
    public static readonly IReadOnlyList<string> Types = [".png", ".jpg", ".jpeg", ".webp", ".gif", ".bmp", ".tif", ".tiff"];

    /// <summary>The longest side of one that has to be made smaller.</summary>
    private const uint Longest = 2048;

    /// <summary>What pictures, or what may be some, come as: text with a picture beside it is looked at in <see cref="Of"/>.</summary>
    public static readonly IReadOnlyList<string> Kinds = [StandardDataFormats.StorageItems, StandardDataFormats.Bitmap];

    /// <summary>The pictures in <paramref name="data"/>. None where it brings words or other files: a table comes with a picture of itself, and the words are meant.</summary>
    public static async Task<IReadOnlyList<Attachment>> Of(DataPackageView data)
    {
        if (data.Contains(StandardDataFormats.StorageItems))
        {
            var paths = (await data.GetStorageItemsAsync()).Select(i => i is StorageFile ? i.Path : "").ToList();
            return paths.All(p => Types.Contains(System.IO.Path.GetExtension(p).ToLowerInvariant())) ? await Read(paths) : [];
        }
        if (!data.Contains(StandardDataFormats.Bitmap) || await Words(data) is not null) return [];
        using var image = await (await data.GetBitmapAsync()).OpenReadAsync();
        return await Make(await Bytes(image), L.Text($"粘贴的图片.{"png"}")) is { } one ? [one] : [];
    }

    /// <summary>The words <paramref name="data"/> is there for. A lone link is not: a browser puts a picture's own beside it.</summary>
    public static async Task<string?> Words(DataPackageView data) =>
        data.Contains(StandardDataFormats.Text) && await data.GetTextAsync() is var text && text.Trim() is { Length: > 0 } said
            && !(data.Contains(StandardDataFormats.Bitmap) && !said.Any(char.IsWhiteSpace) && Uri.TryCreate(said, UriKind.Absolute, out _)) ? text : null;

    /// <summary>The files at <paramref name="paths"/> that are pictures.</summary>
    public static async Task<IReadOnlyList<Attachment>> Read(IEnumerable<string> paths)
    {
        var read = new List<Attachment>();
        foreach (var path in paths)
        {
            try
            {
                if (await Make(await File.ReadAllBytesAsync(path), System.IO.Path.GetFileName(path)) is { } one) read.Add(one);
            }
            catch (Exception e) when (e is IOException or UnauthorizedAccessException) { /* It cannot be read: it does not come along. */ }
        }
        return read;
    }

    /// <summary><paramref name="data"/> as it can be sent: as it is, as a PNG, or smaller as a JPEG. Null when it is no picture.</summary>
    private static async Task<Attachment?> Make(byte[] data, string name)
    {
        if (Attachment.Of(data, name) is { } fit) return fit;
        try
        {
            using var from = new MemoryStream(data).AsRandomAccessStream();
            var image = await BitmapDecoder.CreateAsync(from);
            var called = System.IO.Path.GetFileNameWithoutExtension(name);
            return Attachment.Of(await Encode(image, BitmapEncoder.PngEncoderId, 1), called + ".png")
                ?? Attachment.Of(await Encode(image, BitmapEncoder.JpegEncoderId, Math.Min(1, (double)Longest / Math.Max(image.OrientedPixelWidth, image.OrientedPixelHeight))), called + ".jpg");
        }
        catch (Exception e) when (e is COMException or ArgumentException) { return null; }
    }

    private static async Task<byte[]> Encode(BitmapDecoder image, Guid type, double scale)
    {
        // Scaled before it is turned the way the camera says: the sides are those of the file.
        var size = new BitmapTransform { ScaledWidth = (uint)(image.PixelWidth * scale), ScaledHeight = (uint)(image.PixelHeight * scale), InterpolationMode = BitmapInterpolationMode.Fant };
        var pixels = await image.GetSoftwareBitmapAsync(BitmapPixelFormat.Bgra8, BitmapAlphaMode.Premultiplied, size, ExifOrientationMode.RespectExifOrientation, ColorManagementMode.ColorManageToSRgb);
        using var to = new InMemoryRandomAccessStream();
        var encoder = await BitmapEncoder.CreateAsync(type, to);
        encoder.SetSoftwareBitmap(pixels);
        await encoder.FlushAsync();
        return await Bytes(to);
    }

    private static async Task<byte[]> Bytes(IRandomAccessStream stream)
    {
        stream.Seek(0);
        using var copy = new MemoryStream();
        await stream.AsStreamForRead().CopyToAsync(copy);
        return copy.ToArray();
    }

    /// <summary>A picture as a small square, large on a click. One that cannot be read stays an empty square.</summary>
    public static Button Thumb(Func<Task<byte[]?>> read, string label, double size)
    {
        var small = new Image { Stretch = Stretch.UniformToFill, Width = size, Height = size };
        var button = Parts.Bare(new Border { Child = small, Width = size, Height = size, CornerRadius = Radius.Field, Background = Theme.Up2 }, label, () => { });
        byte[]? image = null;
        small.Loaded += async (_, _) =>
        {
            if (image is not null || (image = await read()) is null) return;
            small.Source = await Source(image, size);
        };
        button.Click += async (_, _) =>
        {
            if (image is not null) await Large(button, image, label);
        };
        return button;
    }

    /// <summary>A whole picture, <paramref name="wide"/> where there is room for that, large on a click.</summary>
    public static Button Whole(byte[] image, string label, double wide)
    {
        var shown = new Image { Stretch = Stretch.Uniform, MaxWidth = wide };
        var button = Parts.Bare(shown, label, () => { });
        shown.Loaded += async (_, _) => shown.Source ??= await Source(image);
        button.Click += async (_, _) => await Large(button, image, label);
        return button;
    }

    private static async Task Large(Button from, byte[] image, string label)
    {
        if (from.XamlRoot is not { } window) return;
        var large = new Image { Stretch = Stretch.Uniform, MaxWidth = window.Size.Width * 0.85, MaxHeight = window.Size.Height * 0.85, Source = await Source(image) };
        var look = new Style(typeof(FlyoutPresenter));
        foreach (var (property, value) in new (DependencyProperty, object)[] { (Control.PaddingProperty, new Thickness(6)), (FrameworkElement.MaxWidthProperty, double.PositiveInfinity), (FrameworkElement.MaxHeightProperty, double.PositiveInfinity) })
            look.Setters.Add(new Setter(property, value));
        new Flyout { Content = Parts.Named(large, label), FlyoutPresenterStyle = look, Placement = FlyoutPlacementMode.Full }.ShowAt(from);
    }

    private static async Task<BitmapImage?> Source(byte[] image, double? side = null)
    {
        var source = new BitmapImage();
        if (side is { } height) (source.DecodePixelType, source.DecodePixelHeight) = (DecodePixelType.Logical, (int)height * 2);
        try
        {
            using var stream = new MemoryStream(image).AsRandomAccessStream();
            await source.SetSourceAsync(stream);
            return source;
        }
        catch (COMException) { return null; }
    }
}
