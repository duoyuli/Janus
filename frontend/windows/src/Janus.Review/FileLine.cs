using Janus.Design;
using Microsoft.UI.Xaml.Controls;

namespace Janus.Review;

/// <summary>Where a file is, the name standing out; in a list of changed ones, with how many lines came and went.</summary>
public static class FileLine
{
    public static Grid Of(string path, int added, int removed, string note = "") =>
        Parts.Row(8, 0, new PathLine(path), note.Length > 0 ? Parts.Text(note, Face.Fine, Theme.Dim)
            : Counts(added, removed));

    /// <summary>`+42 −10`, in the colors of a change.</summary>
    public static StackPanel Counts(int added, int removed) => Parts.Line(5, Parts.Text($"+{added}", Face.MonoText, Theme.Add), Parts.Text($"−{removed}", Face.MonoText, Theme.Del));

    /// <summary>The same for who cannot see it.</summary>
    public static string Said(string path, int added, int removed, string note = "") => note.Length > 0 ? $"{path} {note}" : $"{path} +{added} −{removed}";
}
