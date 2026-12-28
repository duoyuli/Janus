using Janus.Base;
using Janus.Design;
using Janus.State;
using Janus.Wire;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Shapes;

namespace Janus.Shell;

/// <summary>「开始使用 Janus」 as the first page and the foot of the sidebar show it: what is done is ticked, the next step says what it is about, and one that can be taken now
/// opens where it is taken.</summary>
internal static class GetStartedList
{
    /// <summary>The card in the sidebar; closed, or with everything done, it is gone.</summary>
    public static Border Card(AppStore root, GetStarted list)
    {
        var head = Parts.Row(6, 1, Parts.Heading(Parts.Text(list.Title, Face.Strong)), Parts.Text(list.Count, Face.Fine, Theme.Faint), Close(root));
        head.Padding = new(8, 0, 0, 0);
        return new()
        {
            Child = Parts.Column(2, head, Steps(root, list)),
            Background = Theme.Up, BorderBrush = Theme.Edge, BorderThickness = new(1), CornerRadius = Radius.Field, Padding = new(4, 6, 4, 6), Margin = new(0, 6, 0, 6),
        };
    }

    public static Button Close(AppStore root) => Parts.Symbol(Icon.Close, L.Text("关闭清单"), () => _ = root.CloseGetStarted(), Theme.Faint, 10);

    public static StackPanel Steps(AppStore root, GetStarted list) => Parts.Column(0, [.. list.Steps.Select(s => Row(root, s))]);

    private static FrameworkElement Row(AppStore root, GetStarted.Step step)
    {
        var title = Parts.Text(step.Title, step.Next ? Face.Strong : Face.Text, step.Next ? Theme.Ink : step.Done ? Theme.Faint : Theme.Dim, wrap: true);
        if (step.Done) Parts.Named(title, L.Text($"已完成：{step.Title}"));
        FrameworkElement mark = step.Done
            ? Parts.Symbol(Icon.Check, 12, Theme.Add)
            : new Ellipse { Width = 12, Height = 12, Stroke = step.Next ? Theme.Accent : Theme.Faint, StrokeThickness = 1.2 };
        (mark.VerticalAlignment, mark.Margin) = (VerticalAlignment.Top, new(0, 4, 0, 0));
        var line = Parts.Row(8, 1, new Grid { Width = 14, Children = { mark } },
            Parts.Column(2, title, step.Next && step.Note.Length > 0 ? Parts.Text(step.Note, Face.Fine, Theme.Dim, wrap: true) : null),
            step is { Next: true, To: not null } ? Parts.Symbol(Icon.ChevronRight, 10, Theme.Faint) : null);
        line.Padding = new(8, 5, 8, 5);
        if (step.To is not { } to) return line;
        var button = Parts.Bare(line, step.Title, () => root.Take(to));
        button.HorizontalAlignment = HorizontalAlignment.Stretch;
        return button;
    }
}
