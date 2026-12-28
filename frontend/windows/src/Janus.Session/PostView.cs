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
    public static object? Drawn(RecordModel run, Post post) => (run.Who(post.By), new Many<object?>([.. post.Subtasks.Select(s => SubtaskLine.Drawn(run, s.Id))]), Asked(run, post) is { } card ? (card, run.View.Diffs(card)) : null as object, Newest(run, post));

    /// <summary>The card of what <paramref name="post"/> asks the person, while it is open. One left with the delivery is on its card.</summary>
    private static AskCard? Asked(RecordModel run, Post post) => post is { Kind: Post.Kinds.Ask, You: true, Key.Length: > 0 } && run.Delivery.Delivery?.Decisions.Any(d => d.Key == post.Key) != true
        ? run.View.Cards.FirstOrDefault(c => c.Key == post.Key) : null;

    /// <summary>It is the latest delivery, which is looked over in its place; one a later took up is a line.</summary>
    private static bool Newest(RecordModel run, Post post) => post.Kind == Post.Kinds.Delivery && post.Number == run.Delivery.Delivery?.Count;

    /// <param name="beside">Where the links in its words lead.</param>
    /// <param name="within">In the course of its subtask: which one it is about goes without saying, and nothing is folded.</param>
    /// <param name="named">What is above says who this is.</param>
    /// <param name="whole">Whether all of a result shows; null where the person has not folded or opened it and cannot.</param>
    /// <param name="turn">Folds and opens it.</param>
    public static FrameworkElement Of(RecordModel run, Post post, ISystemEffects effects, Beside beside, bool within = false, bool named = false, bool? whole = null, Action? turn = null)
    {
        void Open() => run.Panel.Show(new PanelTab.Subtask(post.Subtask!));
        MarkdownView? Words() => post.Text.Length == 0 ? null : Markdown(post.Text, effects, beside);
        StackPanel? Lines() => post.Lines.Count == 0 ? null : Parts.Column(2, [.. post.Lines.Select(l => Read("· " + l, Theme.Dim))]);

        switch (post.Kind)
        {
            case Post.Kinds.Start:
                var began = Parts.Text(post.Text, Face.Note, Theme.Faint);
                return When(within || post.Subtask is null ? began : Parts.Bare(began, post.Text, Open), post);
            case Post.Kinds.Dispatch:
                return Parts.Column(6, named ? null : Head(null), Parts.Text(post.Title, wrap: true), Parts.Column(0, [.. post.Subtasks.Select(s => SubtaskLine.Of(run, s.Id, s.Scope))]));
            case Post.Kinds.Result:
                var all = within || (whole ?? post.More);
                var said = L.Text($"{run.Who(post.By).Name}：{(all || post.Brief.Length == 0 ? post.Title : post.Brief)}");
                var line = Parts.Row(6, 2, within || post.Subtask is null ? null : Parts.Text(post.Subtask, Face.MonoText, Theme.Faint), new Avatar(run.Root, run.Who(post.By), 16),
                    Parts.Text(said, Face.Note, post.Tone is Tone.Red or Tone.Amber ? Theme.You : Theme.Faint));
                FrameworkElement head = within ? line : Parts.FoldLine(line, said, all, turn ?? Open);
                return Parts.Column(6, When(head, post), !all ? null : Indented(Parts.Column(8, Words(), Lines(), within || post.Subtask is null ? null : Parts.Link(L.Text($"打开 {post.Subtask}"), Open))));
            case Post.Kinds.Ask when Asked(run, post) is { } card:
                return new RequestCard(run.Asks, card, diffs: run.View.Diffs(card));
            case Post.Kinds.Ask:
                return new Border
                {
                    Child = Parts.Column(6, Head(post.Title), post.Text.Length == 0 ? null : Read(post.Text, Theme.Ink, Face.Strong), post.Settled.Length == 0 ? null : Read(post.Settled, Theme.Dim)),
                    Background = Theme.Up, BorderBrush = Theme.Edge, BorderThickness = new(1), CornerRadius = Radius.Pane, Padding = new(16, 12, 16, 12),
                };
            case Post.Kinds.Delivery when Newest(run, post):
                return new DeliveryCard(run.Delivery, () => run.ShowChanges(), beside);
            case Post.Kinds.Delivery:
                return When(Read($"{L.Text($"第 {post.Number} 次交付")} · {post.Text}", Theme.Faint), post);
            default:
                return Parts.Column(6, Head(post.Title), Words(), Lines());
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
    public static Button Of(RecordModel run, string id, string scope = "")
    {
        var task = run.View.Team.Subtask(id);
        var who = run.Who(task?.Member ?? "");
        var number = Parts.Text(id, Face.MonoText, Theme.Faint);
        number.MinWidth = 34;
        var row = Parts.Row(8, 2, number, new Avatar(run.Root, who, 20), Parts.Text(task?.Title ?? id), Parts.Text(who.Name, Face.Note, Theme.Faint),
            task is null ? null : Parts.Text(task.Pill.Text, Face.Note, task.Pill.Tone is Tone.Amber or Tone.Red ? Theme.You : Theme.Faint));
        var line = Across(row, $"{id} {task?.Title} · {who.Name} · {task?.Pill.Text}", () => run.Panel.Show(new PanelTab.Subtask(id)));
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
