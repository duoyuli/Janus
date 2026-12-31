using Janus.Base;
using Janus.Design;
using Janus.People;
using Janus.Platform;
using Janus.Review;
using Janus.State;
using Janus.Wire;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;

namespace Janus.Session;

/// <summary>News of a team (`Post`): what the lead handed out, who began and what they came back with, in the conversation and in the course of a subtask.</summary>
public static class PostView
{
    /// <summary>What <paramref name="post"/> shows of the task besides itself, so that it is drawn again when that changes.</summary>
    public static object? Drawn(RecordModel run, Post post, Conversation? talk = null) =>
        (run.Who(post.By), new Many<object?>([.. post.Subtasks.Select(s => SubtaskLine.Drawn(run, s.Id))]), post.Asked is { } asked ? AskedView.Drawn(run, talk, asked) : null, Newest(run, post));

    /// <summary>It is the latest delivery, which is looked over in its place; one a later took up is a line.</summary>
    private static bool Newest(RecordModel run, Post post) => post.Kind == Post.Kinds.Delivery && post.Number == run.Delivery.Delivery?.Count;

    /// <param name="beside">Where the links in its words lead.</param>
    /// <param name="shown">How what was done with the collaboration tools looks on this page.</param>
    /// <param name="talk">The lead's conversation, where it is in that.</param>
    /// <param name="within">In the course of its subtask: which one it is about goes without saying, and nothing is folded.</param>
    /// <param name="named">What is above says who this is.</param>
    /// <param name="whole">Whether all of a result shows; null where the person has not folded or opened it and cannot.</param>
    /// <param name="turn">Folds and opens it.</param>
    public static FrameworkElement Of(RecordModel run, Post post, ISystemEffects effects, Beside beside, ShownViews shown, Conversation? talk = null, bool within = false, bool named = false, bool? whole = null, Action? turn = null)
    {
        void Open()
        {
            if (post.Subtask is { } about) run.Go(new Shown.Place.Subtask(about));
        }
        FrameworkElement? Words() => post.Text.Length == 0 ? null : post.Markdown ? Markdown(post.Text, effects, beside) : Read(post.Text, Theme.Ink, Face.Text);
        StackPanel? Lines() => post.Lines.Count == 0 ? null : Parts.Column(2, [.. post.Lines.Select(l => Read("· " + l, Theme.Dim))]);

        // The lead's own is under their name; anyone else's says whose it is and on which subtask.
        var others = !within && post.By != SessionTarget.Lead.Id;
        if (post.Act is { } act) return When(shown.Act($"post {post.Seq}", act, others ? run.Who(post.By) : null, others ? post.Subtask : null), post);
        if (post.Asked is { } asked) return AskedView.Of(run, talk, asked, run.Who(asked.By), shown);
        if (post.Submitted is { } submitted) return Folds(string.Join(" · ", new[] { submitted.Title, submitted.Again }.Where(s => s.Length > 0)), post.Brief, loud: false, () => shown.Inside(submitted));
        if (post.Found is { } found) return Folds(found.Title, "", found.Loud, () => shown.Inside(found));
        if (post.Brought is { } brought) return shown.Brought(brought, run.Owner == Owner.Run && brought.Files.Length > 0 ? () => run.ShowChanges() : null);

        switch (post.Kind)
        {
            case Post.Kinds.Start:
                var began = Parts.Text(post.Text, Face.Note, Theme.Faint);
                return When(within || post.Subtask is null ? began : Parts.Bare(began, post.Text, Open), post);
            case Post.Kinds.Dispatch:
                return Parts.Column(6, named ? null : Head(null), Parts.Row(8, 0, Parts.Text(post.Title, wrap: true), post.Progress.Length == 0 ? null : Parts.Text(post.Progress, Face.Note, Theme.Faint)), Subtasks());
            case Post.Kinds.Delivery when Newest(run, post):
                return new DeliveryCard(run.Delivery, () => run.ShowChanges(), beside);
            case Post.Kinds.Delivery:
                return When(Read($"{L.Text($"第 {post.Number} 次交付")} · {post.Text}", Theme.Faint), post);
            default:
                return Parts.Column(6, Head(post.Title), Words(), Lines());
        }

        // Of many, some only once the person wants all.
        StackPanel Subtasks()
        {
            var (key, list) = ($"subtasks {post.Seq}", Parts.Column(0));
            void Fill()
            {
                list.Children.Clear();
                var some = post.Subtasks.Where(s => !s.Folded || shown.Opened.Contains(key)).ToList();
                foreach (var s in some) list.Children.Add(SubtaskLine.Of(run, s.Id, s.Scope, s.Again));
                if (some.Count < post.Subtasks.Count)
                    list.Children.Add(Parts.Link(L.Text($"还有 {post.Subtasks.Count - some.Count} 个"), () =>
                    {
                        shown.Opened.Add(key);
                        Fill();
                    }));
            }
            Fill();
            return list;
        }

        // What someone came back with, in a line: whose it is and what they say; all of it once opened.
        StackPanel Folds(string title, string brief, bool loud, Func<UIElement> inside)
        {
            var (who, all) = (run.Who(post.By), within || (whole ?? true));
            var said = L.Text($"{who.Name}：{(all || brief.Length == 0 ? title : brief)}");
            var line = Parts.Row(6, 2, within || post.Subtask is null ? null : Parts.Text(post.Subtask, Face.MonoText, Theme.Faint), new Avatar(run.Root, who, 16), Parts.Text(said, Face.Note, loud ? Theme.You : Theme.Faint));
            FrameworkElement head = within ? line : Parts.FoldLine(line, said, all, turn ?? Open);
            var there = within || post.Subtask is null ? null : Parts.Link(L.Text($"打开 {post.Subtask}"), Open);
            // Its words start where those over it do.
            if (there is not null) there.Margin = new(-4, 0, 0, 0);
            return Parts.Column(6, When(head, post), !all ? null : Indented(Parts.Column(8, inside(), Lines(), there)));
        }

        FrameworkElement Head(string? title)
        {
            Button? about = null;
            if (!within && title is not null && post.Subtask is { } id)
            {
                about = Parts.Bare(Parts.Text(id, Face.MonoText, Theme.Faint), L.Text($"打开 {id}"), Open);
                about.Padding = new(4, 1, 4, 2);
            }
            // Around the card of who it is, which would lose its place to the time on the same line.
            return When(new Border { Child = SpeakerLine.Of(run.Root, run.Speaker(post.By), string.IsNullOrEmpty(title) ? null : Parts.Text(title, Face.Note, post.Tone == Tone.Red ? Theme.You : Theme.Faint), about), Background = Theme.Clear }, post);
        }
    }

    private static MarkdownView Markdown(string text, ISystemEffects effects, Beside beside)
    {
        var view = new MarkdownView(effects, beside: beside);
        view.Show(text);
        return view;
    }

    private static TextBlock Read(string words, Microsoft.UI.Xaml.Media.Brush color, Face? face = null)
    {
        var text = Parts.Text(words, face ?? Face.Note, color, wrap: true);
        text.IsTextSelectionEnabled = true;
        return text;
    }

    private static Border Indented(UIElement inside) => new() { Child = inside, Padding = new(15, 0, 0, 0) };

    private static FrameworkElement When(FrameworkElement on, Post post)
    {
        ToolTipService.SetToolTip(on, Format.When(post.At, Format.NowMs()));
        return on;
    }
}

/// <summary>A piece of a task's work in a list, which opens it beside the conversation: which it is, who is on it and how it stands.</summary>
public static class SubtaskLine
{
    /// <summary>What <paramref name="id"/>'s line is drawn from.</summary>
    public static object? Drawn(RecordModel run, string id) => run.View.Team.Subtask(id) is { } t ? (t.Title, t.Pill, run.Who(t.Member)) : null;

    /// <param name="scope">What it covers, as a tip.</param>
    /// <param name="again">How one done over goes on.</param>
    public static Button Of(RecordModel run, string id, string scope = "", string again = "")
    {
        var task = run.View.Team.Subtask(id);
        var who = run.Who(task?.Member ?? "");
        var number = Parts.Text(id, Face.MonoText, Theme.Faint);
        number.MinWidth = 34;
        var row = Parts.Row(8, 2, number, new Avatar(run.Root, who, 20), Parts.Text(task?.Title ?? id), Parts.Text(who.Name, Face.Note, Theme.Faint),
            task is null ? null : Parts.Text(task.Pill.Text, Face.Note, task.Pill.Tone is Tone.Amber or Tone.Red ? Theme.You : Theme.Faint));
        if (again.Length > 0)
        {
            var how = Parts.Text(again, Face.Note, Theme.Dim);
            how.Margin = new(70, 2, 0, 0);
            row.RowDefinitions.Add(new() { Height = GridLength.Auto });
            row.RowDefinitions.Add(new() { Height = GridLength.Auto });
            Grid.SetRow(how, 1);
            Grid.SetColumnSpan(how, row.ColumnDefinitions.Count);
            row.Children.Add(how);
        }
        var line = Across(row, string.Join(" · ", new[] { $"{id} {task?.Title}", who.Name, task?.Pill.Text, again }.Where(s => !string.IsNullOrEmpty(s))), () => run.Panel.Show(new PanelTab.Subtask(id)));
        if (scope.Length > 0) ToolTipService.SetToolTip(line, scope);
        return line;
    }

    /// <summary>A line of a list under a rule, a button from edge to edge.</summary>
    public static Button Across(Grid row, string label, Action click)
    {
        (row.Padding, row.BorderBrush, row.BorderThickness) = (new(4, 7, 4, 7), Theme.Line, new(0, 1, 0, 0));
        var button = Parts.Bare(row, label, click);
        (button.HorizontalAlignment, button.BorderThickness, button.CornerRadius) = (HorizontalAlignment.Stretch, new(0), new(0));
        return button;
    }
}
