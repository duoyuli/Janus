using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Media;
using Windows.Foundation;

namespace Janus.Design;

/// <summary>Where something is on this computer, on one line. The folder gives way when there is not room for both: the name is what it is known by, so the path is cut short in its middle.</summary>
public sealed partial class PathLine : Panel
{
    private readonly TextBlock folder, name;

    public PathLine(string path, Face? type = null, Brush? color = null)
    {
        type ??= Face.MonoText;
        // Between its letters too, the mouse is on it.
        Background = Theme.Clear;
        // A folder may end in a separator, which is no name.
        var at = path.TrimEnd('/', '\\').LastIndexOfAny(['/', '\\']) + 1;
        (folder, name) = (Parts.Text(path[..at], type, color ?? Theme.Faint), Parts.Text(path[at..], type, color));
        Children.Add(folder);
        Children.Add(name);
    }

    /// <summary>The path by itself, the whole of it in a tip and for who cannot see it.</summary>
    public static PathLine Of(string path, Face? type = null, Brush? color = null)
    {
        var line = new PathLine(path, type, color);
        ToolTipService.SetToolTip(line, path);
        return Parts.Named(line, path);
    }

    protected override Size MeasureOverride(Size availableSize)
    {
        name.Measure(availableSize);
        folder.Measure(new(Math.Max(0, availableSize.Width - name.DesiredSize.Width), availableSize.Height));
        return new(Math.Min(availableSize.Width, folder.DesiredSize.Width + name.DesiredSize.Width), Math.Max(folder.DesiredSize.Height, name.DesiredSize.Height));
    }

    protected override Size ArrangeOverride(Size finalSize)
    {
        folder.Arrange(new(0, 0, folder.DesiredSize.Width, finalSize.Height));
        name.Arrange(new(folder.DesiredSize.Width, 0, Math.Max(0, Math.Min(name.DesiredSize.Width, finalSize.Width - folder.DesiredSize.Width)), finalSize.Height));
        return finalSize;
    }
}
