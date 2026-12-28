using Janus.Base;
using Janus.Design;
using Janus.State;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Media;
using Microsoft.UI.Xaml.Shapes;

namespace Janus.Employees;

/// <summary>In place of a digital employee's form: every version, newest first; one opened shows what it changed from the one before, and can be put back. The words are the server's
/// (`backend/crates/janus-library/src/employee/history/`).</summary>
internal sealed partial class HistoryView : View
{
    private readonly AppStore root;
    private readonly EmployeesStore store;
    private readonly EmployeeHistory history;
    private readonly KeyedPanel parts = new();

    public HistoryView(AppStore root, EmployeesStore store, EmployeeHistory history)
    {
        (this.root, this.store, this.history) = (root, store, history);
        Content = parts;
        Watch(history, Draw);
    }

    private void Draw()
    {
        if (history.Opened is { } version)
            parts.Show([
                new("bar", history.Restorable, () => Bar(version)),
                new($"version {version}", history.Revision, () => Parts.Loaded(history.Revision, root, () => store.LoadVersion(history), Opened)),
            ]);
        else if (history.List.Value is { } list) parts.Show(list["versions"].Array.Select(v => new Keyed($"{v["version"].Int}", v, () => Row(v))));
        else parts.Show([new("list", history.List, () => Parts.Loaded(history.List, root, () => store.LoadHistory(history), _ => new Grid()))]);
    }

    private Grid Bar(int version)
    {
        Button? restore = null;
        if (history.Restorable is not null)
        {
            restore = Parts.Primary(L.Text("恢复到这一版"), () => _ = store.Restore(history, version));
            ToolTipService.SetToolTip(restore, L.Text("把这一版存成新的一版，现在的内容也留在历史里"));
        }
        var bar = Parts.Row(8, 1, Parts.Plain(L.Text("全部版本"), () => store.OpenVersion(history, null)), new Border(), restore);
        bar.Margin = new(0, 0, 0, 14);
        return bar;
    }

    private Button Row(Json v)
    {
        var reason = v["reason"].Str;
        var words = Parts.Column(3, Heading(v), reason.Length == 0 ? null : Two(reason, 3, Theme.Ink), Two(v["changed"].Str, 2, Theme.Faint));
        words.Padding = new(0, 10, 6, 10);
        var row = Parts.Bare(new Border { Child = words, BorderBrush = Theme.Line, BorderThickness = new(0, 0, 0, 1) }, v["title"].Str, () => store.OpenVersion(history, v["version"].Int));
        row.HorizontalAlignment = HorizontalAlignment.Stretch;
        ToolTipService.SetToolTip(row, L.Text("看这一版和上一版的不同"));
        return row;
    }

    private static TextBlock Two(string words, int lines, Brush color)
    {
        var text = Parts.Text(words, Face.Note, color, wrap: true);
        (text.MaxLines, text.TextTrimming) = (lines, TextTrimming.CharacterEllipsis);
        return text;
    }

    /// <summary>「第 3 版」 with 「当前版本」 on the newest, who saved it, and when.</summary>
    private static Grid Heading(Json v) => Parts.Row(8, 2, Parts.Text(v["title"].Str, Face.Strong), v["current"].Bool == true ? Parts.Tag(L.Text("当前版本")) : null, Parts.Text(v["by"].Str, Face.Note, Theme.Dim),
        Parts.Text(v["when"].Str, Face.Note, Theme.Faint));

    private static StackPanel Opened(Json v)
    {
        var (reason, prompt) = (v["reason"].Str, v["prompt"].Array);
        var said = reason.Length == 0 ? null : Parts.Text(reason, wrap: true);
        StackPanel? lines = null;
        if (prompt.Count > 0)
        {
            lines = Parts.Column(0);
            foreach (var line in prompt) lines.Children.Add(PromptLine(line));
        }
        return Parts.Column(14, Heading(v), said, v["fields"].Array.Count == 0 ? null : Fields(v["fields"].Array), lines is null ? null : Parts.Column(8, Parts.Text(L.Text("指令"), Face.NoteStrong), Parts.Inset(lines)));
    }

    /// <summary>What each field was and is.</summary>
    private static Grid Fields(IReadOnlyList<Json> fields)
    {
        var grid = new Grid { ColumnSpacing = 12, RowSpacing = 7 };
        foreach (var width in new GridLength[] { GridLength.Auto, new(1, GridUnitType.Star), GridLength.Auto, new(1, GridUnitType.Star) }) grid.ColumnDefinitions.Add(new() { Width = width });
        foreach (var f in fields)
        {
            var before = Parts.Text(f["before"].Str, color: Theme.Dim, wrap: true);
            before.TextDecorations = Windows.UI.Text.TextDecorations.Strikethrough;
            var row = grid.RowDefinitions.Count;
            grid.RowDefinitions.Add(new() { Height = GridLength.Auto });
            FrameworkElement[] cells = [Parts.Text(f["label"].Str, color: Theme.Faint), before, Parts.Symbol(Icon.ChevronRight, 10, Theme.Faint), Parts.Text(f["after"].Str, wrap: true)];
            for (var column = 0; column < cells.Length; column++)
            {
                if (cells[column] is TextBlock text) (text.IsTextSelectionEnabled, text.VerticalAlignment) = (true, VerticalAlignment.Top);
                Grid.SetRow(cells[column], row);
                Grid.SetColumn(cells[column], column);
                grid.Children.Add(cells[column]);
            }
        }
        return grid;
    }

    /// <summary>One line of the instructions compared: added with 「+」, removed with 「−」, the unchanged lines between left out as the server's 「…… 3 行没变」.</summary>
    private static UIElement PromptLine(Json line)
    {
        var (change, words) = (line["change"].Str, line["text"].Str);
        if (change == "skipped") return new Border { Child = Parts.Text(words, Face.Note, Theme.Faint), Padding = new(0, 2, 0, 2) };
        var (sign, tint) = change switch { "added" => ("+ ", Theme.Add), "removed" => ("− ", Theme.Del), _ => ("  ", Theme.Clear) };
        var text = Parts.Text(sign + words, Face.MonoText, change == "same" ? Theme.Dim : Theme.Ink, wrap: true);
        (text.IsTextSelectionEnabled, text.Margin) = (true, new(4, 1, 4, 1));
        return new Grid { Children = { new Rectangle { Fill = tint, Opacity = 0.12 }, text } };
    }
}
