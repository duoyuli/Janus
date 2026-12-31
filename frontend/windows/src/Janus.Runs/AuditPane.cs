using System.Text;
using Janus.Base;
using Janus.Design;
using Janus.Platform;
using Janus.State;
using Janus.Wire;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Controls;

namespace Janus.Runs;

/// <summary>The audit log in the panel: whether the task keeps to Janus's rules, and every event the page is drawn from, each opened to what was recorded.</summary>
public sealed partial class AuditPane : View
{
    private readonly RecordModel run;
    private readonly AuditLog log;
    private readonly ISystemEffects effects;
    private readonly KeyedPanel head = new() { Spacing = 4, Padding = new(16, 12, 16, 6) }, rows = new() { Padding = new(16, 0, 16, 20) };
    private readonly ScrollViewer scroll;
    /// <summary>The event that was brought into view last; -1 before the first is.</summary>
    private int? brought = -1;

    public AuditPane(RecordModel run, ISystemEffects effects)
    {
        (this.run, log, this.effects) = (run, run.Audit, effects);
        scroll = new() { Content = rows, HorizontalScrollMode = ScrollMode.Disabled, HorizontalScrollBarVisibility = ScrollBarVisibility.Disabled };
        Grid.SetRow(scroll, 1);
        Content = new Grid { RowDefinitions = { new() { Height = GridLength.Auto }, new() }, Children = { head, scroll } };
        Watch(log, Draw);
        Watch(run, Draw, nameof(RecordModel.Replay));
        _ = log.Load();
    }

    private void Draw()
    {
        var all = log.Rows;
        var from = log.Start(all);
        var (rules, open) = (log.Rules, !log.Rules.Ok || log.RulesOpen);
        var subtasks = TeamView.Of(run.View).Subtasks;
        head.Show([
            new("rules", (rules, open), () => Rules(rules, open)),
            new("filters", (log.Category, log.Subtask, log.Actor, string.Join(' ', log.Actors), string.Join('\n', subtasks.Select(t => t.Title)), all.Count), () => Filters(subtasks, all.Count)),
        ]);
        rows.Show([
            .. log.Failure is { } failure ? [new Keyed("failure", failure, () => ProblemView.Note(failure, run.Root, log.Load))] : Array.Empty<Keyed>(),
            .. !log.Loaded && log.Failure is null ? [new Keyed("reading", null, () => Bits.Quiet(L.Text("正在读取事件…")))] : Array.Empty<Keyed>(),
            .. from > 0 ? [new Keyed("earlier", from, () => Parts.Link(L.Text($"显示更早的 {Math.Min(AuditLog.Batch, from)} 条（还有 {from} 条）"), Earlier))] : Array.Empty<Keyed>(),
            .. all.Skip(from).Select(e => new Keyed($"{e.Seq}", (e, log.Selected == e.Seq, run.Replay == e.Seq), () => Row(e, log.Selected == e.Seq, run.Replay == e.Seq))),
        ]);
        if (log.Loaded && brought != log.Selected) Bring();
    }

    /// <summary>The open event comes into view; with none open the log starts at its newest.</summary>
    private void Bring()
    {
        var first = brought == -1;
        brought = log.Selected;
        if (brought is null && !first) return;
        // Once the rows have their place.
        DispatcherQueue.TryEnqueue(Microsoft.UI.Dispatching.DispatcherQueuePriority.Low, () =>
        {
            rows.UpdateLayout();
            if (brought is { } seq) rows.Of($"{seq}")?.StartBringIntoView(first ? new() { AnimationDesired = false, VerticalAlignmentRatio = 0 } : new() { AnimationDesired = false });
            else scroll.ChangeView(null, scroll.ScrollableHeight, null, disableAnimation: true);
        });
    }

    /// <summary>What is read stays where it is while the earlier ones come in over it.</summary>
    private void Earlier()
    {
        var below = scroll.ExtentHeight - scroll.VerticalOffset;
        log.Earlier();
        Draw();
        scroll.UpdateLayout();
        scroll.ChangeView(null, scroll.ExtentHeight - below, null, disableAnimation: true);
    }

    /// <summary>One line while every rule holds. The list opens by itself when one does not.</summary>
    private StackPanel Rules(AuditRules rules, bool open)
    {
        var line = Parts.FoldLine(Parts.Row(8, 1, Parts.Text(rules.Text, Face.Note, rules.Ok ? Theme.Dim : Theme.You), Parts.Text(rules.Note, Face.Note, Theme.Faint)), $"{rules.Text} {rules.Note}", open, () => log.RulesOpen = !log.RulesOpen);
        if (!open) return Parts.Column(0, line);
        var list = Parts.Column(4, [.. rules.All.Select(Rule)]);
        list.Margin = new(15, 0, 0, 6);
        return Parts.Column(6, line, list);
    }

    private static Grid Rule(AuditRules.Rule rule)
    {
        var mark = Parts.Named(Parts.Symbol(rule.Ok ? Icon.Check : Icon.Close, 11, rule.Ok ? Theme.Faint : Theme.You), rule.Ok ? L.Text("满足") : L.Text("不满足"));
        (mark.Width, mark.VerticalAlignment, mark.Margin) = (14, VerticalAlignment.Top, new(0, 3, 0, 0));
        return Parts.Row(8, 1, mark, Parts.Column(0, Bits.Read(rule.Text), rule.Note.Length == 0 ? null : Bits.Read(rule.Note, color: Theme.Faint)));
    }

    private Grid Filters(Many<Subtask> subtasks, int count)
    {
        var flow = new Flow { Across = 6 };
        flow.Children.Add(Choice(L.Text("事件类别"), AuditLog.Categories, log.Category, to => log.Category = to));
        flow.Children.Add(Choice(L.Text("子任务"), [("", L.Text("全部子任务")), .. subtasks.Select(t => (t.Id, $"{t.Id} {t.Title}"))], log.Subtask, to => log.Subtask = to));
        flow.Children.Add(Choice(L.Text("参与者"), [("", L.Text("全部参与者")), .. log.Actors.Select(a => (a, run.Who(a).Name))], log.Actor, to => log.Actor = to));
        return Parts.Row(8, 0, flow, Parts.Text(L.Text($"{count} 条"), Face.Note, Theme.Faint));
    }

    private static DropDownButton Choice(string label, IReadOnlyList<(string Id, string Name)> all, string now, Action<string> pick)
    {
        var shown = all.FirstOrDefault(o => o.Id == now).Name ?? now;
        var button = Parts.Choice(shown, L.Text($"{label}：{shown}"), all.Select(o => Parts.Pick(o.Name, o.Id == now, () => pick(o.Id))));
        ((TextBlock)button.Content).MaxWidth = 150;
        return button;
    }

    /// <summary>One event: when, who and what. Open, all of it as recorded.</summary>
    private Border Row(RecordEvent e, bool open, bool replayed)
    {
        var number = Parts.Text($"{e.Seq}", Face.MonoText, Theme.Faint);
        (number.Width, number.TextAlignment, number.VerticalAlignment) = (38, TextAlignment.Right, VerticalAlignment.Top);
        var words = Parts.Text(e.Line, wrap: open);
        if (open) (words.MaxLines, words.TextTrimming) = (6, TextTrimming.CharacterEllipsis);
        var who = run.Who(e.Actor).Name + (e.To is { Length: > 0 } to ? $" → {run.Who(to).Name}" : "");
        var about = string.Join("   ", new[] { Format.Clock(e.At), who, e.Subtask is { Length: > 0 } t ? t + (e.Attempt is { } n ? $" #{n}" : "") : "", e.Type }.Where(s => s.Length > 0));
        var line = Parts.Bare(Parts.Row(10, 1, number, Parts.Column(1, words, Parts.Text(about, Face.Fine, Theme.Faint))), $"{e.Seq} {e.Line} {about}", () => log.Selected = open ? null : e.Seq);
        line.Padding = new(0, 6, 6, 7);
        line.HorizontalAlignment = HorizontalAlignment.Stretch;
        AutomationProperties.SetItemStatus(line, open ? L.Text("已展开") : L.Text("已收起"));
        var column = Parts.Column(4, line);
        if (open)
        {
            var whole = new CodeBox(effects, Encoding.UTF8.GetString(e.Json.Utf8(pretty: true))) { Margin = new(48, 0, 0, 10) };
            var back = Bits.Tip(Parts.Plain(L.Text("回放到这里"), () => run.GoTo(e.Seq)), L.Text($"看第 {e.Seq} 条事件时的样子"));
            (back.Margin, back.HorizontalAlignment) = (new(48, 0, 0, 10), HorizontalAlignment.Left);
            column.Children.Add(whole);
            column.Children.Add(back);
        }
        return new() { Child = column, Background = replayed ? Theme.Up2 : null, BorderBrush = Theme.Line, BorderThickness = new(0, 1, 0, 0) };
    }
}
