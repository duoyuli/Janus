using Janus.Base;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;

namespace Janus.Design;

public static partial class Parts
{
    /// <summary>What a page reads, as far as it is: <paramref name="ready"/> once there is something, why there is nothing with 「重试」, or that it is on its way.</summary>
    public static UIElement Loaded<T>(Loadable<T> from, IProblemHost host, Func<Task> retry, Func<T, UIElement> ready) where T : class =>
        from.Value is { } value ? ready(value)
        : from.Problem is { } problem ? ProblemView.Note(problem, host, retry)
        : Reading();

    /// <summary>The ring that turns beside what goes on.</summary>
    public static ProgressRing Turning(double size) => new() { Width = size, Height = size, MinWidth = 0, MinHeight = 0 };

    /// <summary>A thing on its way.</summary>
    public static StackPanel Reading(string? words = null) => Line(8, Turning(14), Text(words ?? L.Text("正在读取…"), Face.Note, Theme.Faint));
}
