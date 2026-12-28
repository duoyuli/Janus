using Janus.Base;
using Janus.Design;
using Janus.Wire;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Shapes;

namespace Janus.Session;

/// <summary>The agent's own plan over the composer: one line with the step it is on, that opens to every step.</summary>
public static class PlanStrip
{
    public static FrameworkElement Make(IReadOnlyList<PlanStep> steps, bool open, Action turn)
    {
        var count = L.Text($"计划 {steps.Count(s => s.State == PlanStep.States.Completed)}/{steps.Count}");
        var now = open ? null : steps.FirstOrDefault(s => s.State == PlanStep.States.InProgress);
        var line = Parts.FoldLine(Parts.Row(8, 1, Parts.Text(count, Face.Note, Theme.Faint), now is null ? null : Parts.Text(now.Text, Face.Note, Theme.Dim)), now is null ? count : $"{count} · {now.Text}", open, turn);
        if (!open) return line;
        // A long plan scrolls in its place and leaves the conversation its room.
        return Parts.Column(4, line, new ScrollViewer { Content = Steps(steps), MaxHeight = 200, Padding = new(17, 0, 12, 0) });
    }

    /// <summary>Each step with a mark for how far it is.</summary>
    public static StackPanel Steps(IReadOnlyList<PlanStep> steps) => Parts.Column(6, [.. steps.Select(step =>
    {
        var now = step.State == PlanStep.States.InProgress;
        var row = Parts.Row(8, 1, Mark(step.State, now), Parts.Text(step.Text, Face.Note, now ? Theme.Ink : step.Over ? Theme.Faint : Theme.Dim, wrap: true));
        AutomationProperties.SetItemStatus(row, step.State switch
        {
            PlanStep.States.Completed => L.Text("已完成"),
            PlanStep.States.InProgress => L.Text("进行中"),
            PlanStep.States.Skipped => L.Text("已跳过"),
            PlanStep.States.Failed => L.Text("失败"),
            _ => L.Text("未开始"),
        });
        return row;
    })]);

    private static Border Mark(PlanStep.States state, bool now)
    {
        var ink = now ? Theme.Ink : Theme.Faint;
        UIElement drawn = state switch
        {
            PlanStep.States.Completed => Parts.Symbol(Icon.Check, 10, ink),
            PlanStep.States.Failed => Parts.Symbol(Icon.Close, 9, ink),
            PlanStep.States.Skipped => new Rectangle { Width = 8, Height = 1.2, Fill = ink },
            _ => new Ellipse { Width = 8, Height = 8, Stroke = ink, StrokeThickness = now ? 2.5 : 1.2 },
        };
        // In the middle of the first line, however many the words take.
        return new() { Child = drawn, Width = 14, Height = 18, VerticalAlignment = VerticalAlignment.Top };
    }
}
