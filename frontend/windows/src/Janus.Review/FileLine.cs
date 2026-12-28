using Janus.Design;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Windows.Foundation;

namespace Janus.Review;

/// <summary>Where a file is, the name standing out; in a list of changed ones, with how many lines came and went.</summary>
public static class FileLine
{
    public static Grid Of(string path, int added, int removed, string note = "") =>
        Parts.Row(8, 0, new PathLine(path), note.Length > 0 ? Parts.Text(note, Face.Fine, Theme.Dim)
            : Counts(added, removed));

    /// <summary>`+42 −10`, in the colors of a change.</summary>
    public static StackPanel Counts(int added, int removed) => Parts.Line(5, Parts.Text($"+{added}", Face.MonoText, Theme.Add), Parts.Text($"−{removed}", Face.MonoText, Theme.Del));

    /// <summary>The path by itself.</summary>
    public static FrameworkElement Where(string path) => Parts.Named(new PathLine(path), path);

    /// <summary>The same for who cannot see it.</summary>
    public static string Said(string path, int added, int removed, string note = "") => note.Length > 0 ? $"{path} {note}" : $"{path} +{added} −{removed}";

    /// <summary>The folder gives way when there is not room for both: the name is what the file is known by.</summary>
    private sealed partial class PathLine : Panel
    {
        private readonly TextBlock folder, name;

        public PathLine(string path)
        {
            var at = path.LastIndexOfAny(['/', '\\']) + 1;
            (folder, name) = (Parts.Text(path[..at], Face.MonoText, Theme.Faint), Parts.Text(path[at..], Face.MonoText));
            Children.Add(folder);
            Children.Add(name);
        }

        protected override Size MeasureOverride(Size room)
        {
            name.Measure(room);
            folder.Measure(new(Math.Max(0, room.Width - name.DesiredSize.Width), room.Height));
            return new(Math.Min(room.Width, folder.DesiredSize.Width + name.DesiredSize.Width), Math.Max(folder.DesiredSize.Height, name.DesiredSize.Height));
        }

        protected override Size ArrangeOverride(Size room)
        {
            folder.Arrange(new(0, 0, folder.DesiredSize.Width, room.Height));
            name.Arrange(new(folder.DesiredSize.Width, 0, Math.Max(0, Math.Min(name.DesiredSize.Width, room.Width - folder.DesiredSize.Width)), room.Height));
            return room;
        }
    }
}
