using Janus.Base;
using Janus.Design;
using Janus.State;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Automation.Peers;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Media;
using Microsoft.UI.Xaml.Media.Imaging;
using Microsoft.UI.Xaml.Shapes;

namespace Janus.People;

/// <summary>Someone's face: a digital employee's picture when they have one, else head and shoulders in their color; an Agent itself is its kind's mark on grey.</summary>
public sealed partial class Avatar : View
{
    /// <param name="chosen">A picture to show instead, such as one chosen in the editor and not saved yet.</param>
    public Avatar(AppStore store, Person person, double size = 22, byte[]? chosen = null)
    {
        var box = new Border { Width = size, Height = size, CornerRadius = new(size * 0.22), HorizontalAlignment = HorizontalAlignment.Left, VerticalAlignment = VerticalAlignment.Center };
        Content = box;
        AutomationProperties.SetAccessibilityView(this, AccessibilityView.Raw);
        if (person.AgentKind is { } kind)
        {
            box.Background = Theme.Up2;
            box.Child = new AgentLogo(kind, size * 0.625) { HorizontalAlignment = HorizontalAlignment.Center, VerticalAlignment = VerticalAlignment.Center };
        }
        else if (chosen is not null) box.Background = Picture(chosen, size);
        else Watch(store.Pictures, () =>
        {
            var picture = store.Pictures.Of(person.Id);
            box.Background = picture is null ? null : Picture(picture, size);
            box.Child = picture is null ? Silhouette(person.Hue, size) : null;
        }, person.Id);
    }

    private static ImageBrush Picture(byte[] file, double size)
    {
        // Drawn small from a large picture it would be rough: it is read at about the size it shows, twice that for a screen that draws finer.
        var image = new BitmapImage { DecodePixelType = DecodePixelType.Logical, DecodePixelWidth = (int)Math.Ceiling(size) };
        _ = image.SetSourceAsync(new MemoryStream(file).AsRandomAccessStream());
        return new() { ImageSource = image, Stretch = Stretch.UniformToFill };
    }

    /// <summary>Someone who has no picture.</summary>
    private static Canvas Silhouette(Hue hue, double size)
    {
        var drawn = new Canvas { Width = size, Height = size, Clip = new() { Rect = new(0, 0, size, size) } };
        void Put(Shape shape, double x, double y, double side)
        {
            (shape.Width, shape.Height, shape.Fill) = (side * size, side * size, hue.Brush());
            Canvas.SetLeft(shape, x * size);
            Canvas.SetTop(shape, y * size);
            drawn.Children.Add(shape);
        }
        Put(new Rectangle { Opacity = 0.2 }, 0, 0, 1);
        Put(new Ellipse(), 0.33, 0.2, 0.34);
        Put(new Ellipse(), 0.17, 0.61, 0.66);
        return drawn;
    }
}

/// <summary>The faces of who is on something, side by side; past the most that show, the rest are a number.</summary>
public sealed partial class Avatars : UserControl
{
    public Avatars(AppStore store, IReadOnlyList<Person> people, double size = 20, int most = 5)
    {
        IsTabStop = false;
        var line = Parts.Line(2);
        foreach (var person in people.Take(most)) line.Children.Add(new Avatar(store, person, size));
        if (people.Count > most)
        {
            var rest = Parts.Text($"+{people.Count - most}", Face.Fine, Theme.Faint);
            rest.Margin = new(3, 0, 0, 0);
            line.Children.Add(rest);
        }
        Content = line;
        Parts.Named(this, string.Join(L.Text("、"), people.Select(p => p.Name)));
    }
}
