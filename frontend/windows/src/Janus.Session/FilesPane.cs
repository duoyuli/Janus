using Janus.Base;
using Janus.Design;
using Janus.Review;
using Janus.State;
using Janus.Wire;
using Microsoft.UI.Xaml.Controls;

namespace Janus.Session;

/// <summary>What the work wrote, in the panel: the pages published, the documents, each subtask's own files.</summary>
public sealed partial class FilesPane : View
{
    private readonly RecordModel run;
    private readonly SideWindows windows;
    private readonly KeyedPanel rows = new();

    public FilesPane(RecordModel run, SideWindows windows)
    {
        (this.run, this.windows) = (run, windows);
        Content = PanelTabs.Scroll(rows);
        Watch(run, Draw, nameof(RecordModel.View));
    }

    private void Draw()
    {
        var made = Made.Of(run.View);
        rows.Show([
            .. made.None ? [new Keyed("none", null, () => Parts.Text(L.Text("它写的文档、网页和报告会出现在这里。"), Face.Note, Theme.Faint, wrap: true))] : Array.Empty<Keyed>(),
            .. made.Pages.Select(p => new Keyed($"page {p.Artifact}", p, () => new Border { Child = new ArtifactCard(run, p), Padding = new(0, 4, 0, 4) })),
            .. made.Documents.Select(d => new Keyed($"doc {d.Path}", d, () => OutputLine.Of(d.Name, Format.Path(d.Folder), Format.Path(d.Path), Icon.Files, from => OutputLine.Open(run, windows, d.Path, from), place: true))),
            .. made.Files.Select(o => new Keyed($"file {o.Seq} {o.Path}", o, () => OutputLine.Of(run, windows, o))),
        ]);
    }
}

/// <summary>Something the work made, in a list: its changes open in the panel to review, a file in a window of its own.</summary>
public static class OutputLine
{
    public static Button Of(RecordModel run, SideWindows windows, Output output) =>
        Of(output.Name, string.Join(" · ", new[] { output.Subtask, output.About }.Where(s => s.Length > 0)), L.Text($"{Format.Path(output.Path)} · 尝试 {output.Attempt} · sha256 {output.Hash}…"),
            output.IsDiff ? Icon.Changes : Icon.Files, from =>
            {
                if (output.IsDiff) run.ShowChanges(output);
                else Open(run, windows, output.Path, from);
            });

    internal static Button Of(string name, string detail, string tip, Icon icon, Action<Button> open, bool place = false)
    {
        Button line = null!;
        line = SubtaskLine.Across(Parts.Row(10, 1, Parts.Symbol(icon, 14, Theme.Dim), Parts.Column(1, Parts.Text(name), detail.Length == 0 ? null : place ? new PathLine(detail, Face.Note, Theme.Faint) : Parts.Text(detail, Face.Note, Theme.Faint))),
            detail.Length == 0 ? name : $"{name} · {detail}", () => open(line));
        ToolTipService.SetToolTip(line, tip);
        return line;
    }

    internal static void Open(RecordModel run, SideWindows windows, string path, Button from) => new Documents(run.Root, windows).Open(new(run.Root.Api, run.Path), path, from);
}
