using Janus.Base;
using Janus.Design;
using Janus.State;
using Janus.Wire;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Windows.Graphics;

namespace Janus.Review;

/// <summary>The panel's changes: which branch they go to, then the whole task's diff or one subtask's to review; of a conversation without one, what its agent
/// edited, to read.</summary>
public sealed partial class ChangesPane : View
{
    private readonly Reviews reviews;
    private readonly SideWindows windows;
    private readonly bool chat;
    /// <summary>What stands over the diff on screen.</summary>
    private Border top = new();
    /// <summary>What is shown while there is no diff: where the result goes, and the files a conversation edited, each with whether it is open.</summary>
    private readonly Border place = new();
    private readonly KeyedPanel files = new();
    private readonly ScrollViewer list;
    private readonly Dictionary<string, bool> opened = [];
    private DiffReview? shown;

    public ChangesPane(Reviews reviews, SideWindows windows, bool chat)
    {
        (this.reviews, this.windows, this.chat) = (reviews, windows, chat);
        list = new() { Content = Parts.Column(0, place, files), Padding = new(16, 4, 16, 20) };
        Watch(reviews, Draw);
    }

    /// <summary>The diff under review; null while there is none.</summary>
    public DiffPane? Diff => Content as DiffPane;

    private void Draw()
    {
        var changes = reviews.Changes;
        if (reviews.Shown is not { } output)
        {
            shown = null;
            if (Content != list) Content = list;
            place.Child = Place(changes);
            files.Show(changes.Edited.Count == 0 ? [new("", null, () => Parts.Text(chat ? L.Text("它用编辑工具改的文件会显示在这里。") : L.Text("还没有改动。"), Face.Note, Theme.Faint, wrap: true))]
                : changes.Edited.Select((f, i) => new Keyed(f.Path, (f, changes.Folder), () => Edited(f, changes.Folder, i == 0))));
            return;
        }
        var review = reviews.Of(output);
        // Another diff is another review, with its own files open.
        if (shown != review)
        {
            shown = review;
            Content = new DiffPane(reviews, review, top = new());
        }
        top.Child = Parts.Column(0, Place(changes), Which(changes, output), changes.Diffs.Contains(output) ? null : Newer());
    }

    private Grid Which(Changes changes, Output output)
    {
        FrameworkElement which = changes.Diffs.Count > 1
            ? Parts.Choice(changes.Label(output), L.Text("看哪一部分的改动"), changes.Diffs.Select(d => Parts.Pick(changes.Label(d), d.Path == output.Path || d.OfRun && output.OfRun, () => reviews.Ask(d))))
            : Parts.Text(changes.Label(output), Face.Note, Theme.Dim);
        which.HorizontalAlignment = HorizontalAlignment.Left;
        var row = Parts.Row(8, 0, which, Parts.Symbol(Icon.NewWindow, L.Text("在单独的窗口里审阅"), () => OpenWindow(output)));
        row.MinHeight = 34;
        return row;
    }

    private void OpenWindow(Output output)
    {
        var title = output.OfRun ? L.Text($"审阅整个任务的改动 · {output.Name}") : L.Text($"审阅 {output.Subtask} 的改动 · {output.Name}");
        windows.Show("changes", output.Path, title, this, new SizeInt32(1040, 760), new SizeInt32(720, 480), () => new DiffPane(reviews, reviews.Of(output)));
    }

    private static TextBlock Newer()
    {
        var note = Parts.Text(L.Text("后来又有新的改动。这里还是你写评论时的那一份，评论发出去或删掉后换成最新的。"), Face.Note, Theme.You, wrap: true);
        note.Margin = new(0, 0, 0, 8);
        return note;
    }

    private StackPanel Edited(EditedFile f, string folder, bool first)
    {
        var path = CallDiff.In(f.Path, folder);
        return Parts.Fold(() => FileLine.Of(path, f.Added, f.Removed), FileLine.Said(path, f.Added, f.Removed), opened.GetValueOrDefault(f.Path, first), open => opened[f.Path] = open,
            () => Parts.Column(6, [.. f.Edits.Select(e => Code.Lines(e))]));
    }

    // MARK: Where the result goes

    private Grid? Place(Changes changes)
    {
        if (changes.Git is not { } git) return null;
        static Grid Line(UIElement icon, string text)
        {
            var words = Parts.Text(text, Face.Note, Theme.Dim, wrap: true);
            words.IsTextSelectionEnabled = true;
            return Parts.Row(8, 1, icon, words);
        }
        var said = Parts.Column(4, Line(Parts.Branch(), git.From), Line(Parts.Symbol(Icon.Into, 12), git.To));
        if (git.Look is { } look)
        {
            var command = Parts.Text(look.Command, Face.MonoText, wrap: true);
            command.IsTextSelectionEnabled = true;
            said.Children.Add(Parts.Text(look.Text, Face.Note, Theme.Dim, wrap: true));
            said.Children.Add(Parts.Row(6, 0, command, Parts.Symbol(Icon.Copy, L.Text("复制命令"), () =>
            {
                reviews.Record.Root.Services.Effects.Copy(look.Command);
                reviews.Record.Root.Show(L.Text("已复制"));
            }, size: 12)));
        }
        Button? more = null;
        if (git.Targets.Count > 1)
        {
            var menu = new MenuFlyout();
            foreach (var target in git.Targets)
            {
                var item = Parts.Pick(target.Label, target.Chosen, () => _ = reviews.Record.Act(target.Body));
                item.IsEnabled = !target.Chosen;
                menu.Items.Add(item);
            }
            more = Parts.Symbol(Icon.More, L.Text("结果合并到哪里"), () => { });
            more.Flyout = menu;
        }
        var row = Parts.Row(8, 0, said, more);
        row.Margin = new(0, 8, 0, 8);
        return row;
    }
}
