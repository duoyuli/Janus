using Janus.Base;
using Janus.Design;
using Janus.State;
using Janus.Wire;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Controls;

namespace Janus.Solos;

/// <summary>One consolidation of a project's memory: what it came to, memory by memory, to look at and to undo, beside the session that did it.</summary>
public sealed partial class ConsolidationPage : View
{
    private readonly AppStores stores;
    private readonly RecordModel run;
    private readonly UIElement session;
    private readonly KeyedPanel changes = new() { Spacing = 14 };
    private readonly HashSet<int> open = [];
    private (string, string?)? shown;
    private ContentControl conversation = new();

    private AppStore Store => stores.Root;
    private MemoryStore Memory => stores.Memory;

    /// <param name="session">The conversation of the session.</param>
    public ConsolidationPage(AppStores stores, RecordModel run, UIElement session)
    {
        (this.stores, this.run, this.session) = (stores, run, session);
        Watch(run, Draw, nameof(RecordModel.View));
        Watch(Memory, Draw);
        _ = Memory.LoadConsolidation(run.Id);
    }

    private void Draw()
    {
        if (run.View.Consolidation is not { } record) return;
        var project = Memory.ProjectOf(run.Id) is { } of ? Store.Project(of) : null;
        if (shown != (record.Title, project?.Name)) Content = Page(record.Title, project);
        shown = (record.Title, project?.Name);
        changes.Show([new("outcome", record, () => Outcome(record)), .. Changed(Memory.Changes(run.Id))]);
    }

    private Grid Page(string title, Project? project)
    {
        if (changes.Parent is Border old) (old.Child, conversation.Content) = (null, null);
        var from = project is null ? null : Parts.Line(6, Parts.Crumb(project.Name, () => Store.Open(new Screen.Project(project.Id))), Parts.Crumb(L.Text("项目记忆"), () => Store.Open(new Screen.Memory(project.Id))));
        var bar = Parts.Row(6, 1, from, Parts.Heading(Parts.Text(title, Face.Strong)));
        (bar.MinHeight, bar.Padding) = (48, new(20, 0, 16, 0));
        var side = new ScrollViewer { Content = new Border { Child = changes, Padding = new(20) }, HorizontalScrollBarVisibility = ScrollBarVisibility.Disabled };
        var line = new Border { Child = side, BorderBrush = Theme.Line, BorderThickness = new(1, 0, 0, 0) };
        var page = new Grid { ColumnDefinitions = { new(), new() { Width = new(360) } }, RowDefinitions = { new() { Height = GridLength.Auto }, new() } };
        foreach (var (part, row, column, across) in new[] { (bar, 0, 0, 2), ((FrameworkElement)(conversation = new() { Content = session, HorizontalContentAlignment = HorizontalAlignment.Stretch, VerticalContentAlignment = VerticalAlignment.Stretch, IsTabStop = false }), 1, 0, 1), (line, 1, 1, 1) })
        {
            Grid.SetRow(part, row);
            Grid.SetColumn(part, column);
            Grid.SetColumnSpan(part, across);
            page.Children.Add(part);
        }
        return page;
    }

    /// <summary>What it came to: the agent's words once it is done, or why it stopped short.</summary>
    private UIElement Outcome(ConsolidationOutcome record)
    {
        if (record.Done is { } done) return Reads(Parts.Text(done, wrap: true));
        if (record.Unfinished is not { } unfinished) return Parts.Empty(L.Text("正在整理。改了什么会列在这里。"));
        return record.Problem is { } problem ? ProblemView.Note(problem with { Context = unfinished }, Store) : Said(unfinished);
    }

    private static TextBlock Reads(TextBlock text)
    {
        text.IsTextSelectionEnabled = true;
        return text;
    }

    private static Border Said(string words) => Parts.Inset(Parts.Text(words, Face.Note, Theme.Dim, wrap: true));

    /// <summary>What it changed: what it did to each and why, the memory before and after when opened, and undoing the whole of it.</summary>
    private IEnumerable<Keyed> Changed(ConsolidationChanges? all)
    {
        if (all is null || all.All.Count == 0) yield break;
        yield return new("title", (all.All.Count, all.CanUndo), () =>
        {
            Button? undo = null;
            if (all.CanUndo)
            {
                undo = Parts.Plain(L.Text("撤销这次整理…"), () => _ = Memory.Undo(run.Id));
                ToolTipService.SetToolTip(undo, L.Text("改写的记忆回到整理之前，删掉的恢复；之后又改过的不动"));
            }
            return Lines.Title(L.Text($"改了 {all.All.Count} 条"), action: undo);
        });
        if (all.Undone is { } undone) yield return new("undone", undone, () => Said(undone));
        yield return new("changes", (all.All, open.Count, string.Join(',', open)), () =>
        {
            var rows = Parts.Column(0);
            foreach (var (change, i) in all.All.Select((c, i) => (c, i))) rows.Children.Add(Row(change, i));
            return rows;
        });
    }

    private StackPanel Row(ConsolidationChanges.Change change, int n)
    {
        var on = open.Contains(n);
        var line = Lines.Line(Parts.Tag(change.Did), Lines.Two(change.Title, change.Why), Parts.Symbol(on ? Icon.ChevronDown : Icon.ChevronRight, 10, Theme.Faint), change.Title, () =>
        {
            if (!open.Remove(n)) open.Add(n);
            Draw();
        });
        if (line is Border { Child: Button button }) AutomationProperties.SetItemStatus(button, on ? L.Text("已展开") : L.Text("已收起"));
        return Parts.Column(0, line, on ? new Border { Child = Parts.Column(10, Side(L.Text("之前"), change.Before), Side(L.Text("之后"), change.After)), Padding = new(8, 0, 8, 12) } : null);
    }

    /// <summary>One side of a change: the memory's title and body, or that there was none.</summary>
    private static StackPanel Side(string name, (string Title, string Body)? memory) => Parts.Column(2, Parts.Text(name, Face.Note, Theme.Faint),
        memory is { } m ? Reads(Parts.Text(m.Title, Face.NoteStrong, wrap: true)) : Parts.Text(L.Text("（没有）"), Face.Note, Theme.Faint),
        memory is { } text ? Reads(Parts.Text(text.Body, Face.Note, Theme.Dim, wrap: true)) : null);
}
