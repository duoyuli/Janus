using Janus.Base;
using Janus.Design;
using Janus.People;
using Janus.State;
using Janus.Wire;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;

namespace Janus.Review;

/// <summary>
/// The delivery in the conversation, reviewed one round at a time. While nothing goes on after it the card is the whole review: the lead's conclusion, what the round made,
/// what is not resolved, what the person has to decide, then where the result is. At any other stage it folds to one line that says who it waits on.
/// </summary>
public sealed partial class DeliveryCard : View
{
    /// <summary>A report longer than this that stands for the conclusion is previewed.</summary>
    private const int Long = 360;

    private readonly DeliveryReview review;
    private readonly Action showChanges;
    private readonly Beside beside;
    private readonly KeyedPanel parts = new() { Spacing = 12 };

    /// <param name="showChanges">Opens the panel at the changes.</param>
    /// <param name="beside">Where the links in the lead's words lead.</param>
    public DeliveryCard(DeliveryReview review, Action showChanges, Beside beside)
    {
        (this.review, this.showChanges, this.beside) = (review, showChanges, beside);
        Content = new Border { Child = parts, Background = Theme.Up, BorderBrush = Theme.Edge, BorderThickness = new(1), CornerRadius = Radius.Pane, Padding = new(18, 16, 18, 16) };
        Watch(review, Draw);
        Watch(review.Record.Root, Draw, nameof(AppStore.Setup));
    }

    private void Draw()
    {
        Visibility = review.Delivery is null ? Visibility.Collapsed : Visibility.Visible;
        if (review.Delivery is not { } d) return;
        parts.Show(Pieces(d));
    }

    /// <summary>Each made again only when it says something else: the record is read at every event, and what is open or written in a piece stays.</summary>
    private IEnumerable<Keyed> Pieces(Delivery d)
    {
        if (!d.Full)
        {
            yield return new("line", (d.N, d.Line, d.Waits, review.Open), () => Line(d));
            if (d.Held) yield return new("held", null, Held);
            if (!review.Open) yield break;
        }
        yield return new("head", (d.N, d.Count, d.At, review.Record.Who(Reviews.Lead)), () => Head(d));
        if (d.Headline.Length > 0 || d.Summary.Length > 0) yield return new("conclusion", (d.Headline, d.Summary, review.ReportOpen), () => Conclusion(d));
        if (d.Reports.Count > 0 || d.ChangedFiles.Length > 0) yield return new("result", (d.ResultHeading, d.Reports, d.ChangedFiles, d.Changed), () => Result(d));
        if (d.Unresolved.Length > 0) yield return new("unresolved", (d.Unresolved, d.Waits, d.IssuesPage), () => Unresolved(d));
        if (d.Decisions.Count > 0)
        {
            yield return new("decisions", d.DecisionsHeading, () => Parts.Heading(Parts.Text(d.DecisionsHeading, Face.NoteStrong, Theme.Dim)));
            foreach (var card in d.Decisions) yield return new(card.Key, card, () => new RequestCard(review.Asks, card));
        }
        if (d.MergeNote.Count > 0) yield return new("merge", (d.MergeNote, d.MergeWaits, d.Asked), () => Merge(d));
        if (d.CritiqueNote.Length > 0) yield return new("critique", d.CritiqueNote, () => Said(d.CritiqueNote, Face.Note, Theme.Faint));
        if (d.Headline.Length > 0 && d.Summary.Length > 0)
            yield return new("report", d.Summary, () => Parts.Fold(() => Parts.Text(L.Text("负责人的完整报告"), Face.Note, Theme.Dim), L.Text("负责人的完整报告"), false, _ => { }, () => Markdown(d.Summary)));
        if (d.Suggestions.Count > 0) yield return new("suggestions", (d.Suggestions, review.Place is not null), () => Suggestions(d));
        if (review.ToKeep is not null) yield return new("keep", null, Keep);
    }

    private Button Line(Delivery d)
    {
        var n = L.Text($"第 {d.N} 次交付");
        var line = Parts.Text(d.Line, color: d.Waits ? Theme.You : Theme.Dim, wrap: true);
        (line.MaxLines, line.TextTrimming) = (2, TextTrimming.CharacterEllipsis);
        return Parts.FoldLine(Parts.Row(8, 1, Parts.Text(n), line), $"{n} {d.Line}", review.Open, () => review.Open = !review.Open);
    }

    private Flow Held()
    {
        var on = Parts.Primary(L.Text("让它接着做"), () => _ = review.HandBack());
        var done = Parts.Plain(L.Text("按现在的样子交付"), () => _ = review.Finish());
        ToolTipService.SetToolTip(on, L.Text("交还负责人，它接着做你交代的事"));
        ToolTipService.SetToolTip(done, L.Text("这一轮做到哪里就交付到哪里，交付时合并"));
        var row = new Flow();
        row.Children.Add(on);
        row.Children.Add(done);
        return row;
    }

    private Grid Head(Delivery d)
    {
        var lead = review.Record.Who(Reviews.Lead).Person;
        return Parts.Row(8, 1, new Avatar(review.Record.Root, lead, 20), Parts.Text(d.Count > 1 ? L.Text($"{lead.Name} 第 {d.N} 次交付") : L.Text($"{lead.Name} 交付"), Face.Note, Theme.Dim),
            EventTime.Of(Format.Clock(d.At), d.Seq, review.Record.Audited));
    }

    /// <summary>The lead's conclusion; a lead that wrote none has its report here instead, previewed.</summary>
    private FrameworkElement Conclusion(Delivery d)
    {
        if (d.Headline.Length > 0) return Markdown(d.Headline, Face.Section);
        var report = Markdown(d.Summary);
        if (d.Summary.Length <= Long) return report;
        return Parts.Column(4, new Border { Child = report, MaxHeight = review.ReportOpen ? double.PositiveInfinity : 8 * Reading.LineHeight },
            Parts.Link(review.ReportOpen ? L.Text("收起") : L.Text("显示全文"), () => review.ReportOpen = !review.ReportOpen));
    }

    /// <summary>The pages the lead published, as their cards in the conversation, and the files changed.</summary>
    private StackPanel Result(Delivery d)
    {
        var made = Parts.Column(6, Parts.Heading(Parts.Text(d.ResultHeading, Face.NoteStrong, Theme.Dim)));
        foreach (var report in d.Reports) made.Children.Add(new ArtifactCard(review.Record, report));
        if (d.ChangedFiles.Length == 0) return made;
        var changes = Parts.Link(L.Text("看改动"), showChanges);
        if (d.Changed.Count > 0) ToolTipService.SetToolTip(changes, string.Join('\n', d.Changed));
        made.Children.Add(Parts.Row(10, 0, Said(d.ChangedFiles, Face.Text), changes));
        return made;
    }

    /// <summary>How much is not resolved, and the page it is listed on, where the person answers each.</summary>
    private StackPanel Unresolved(Delivery d) =>
        Parts.Column(6, Said(d.Unresolved, Face.Text, d.Waits ? Theme.You : Theme.Dim), d.IssuesPage is { } page ? new ArtifactCard(review.Record, page) : null);

    /// <summary>Where the result is, and whose words it was merged by. One on no branch stands apart in the color of what waits for the person: that it is not, why, and last what they can do.</summary>
    private static Border Merge(Delivery d)
    {
        var where = Parts.Column(3);
        for (var i = 0; i < d.MergeNote.Count; i++)
        {
            var (first, last) = (i == 0, i == d.MergeNote.Count - 1);
            var (face, color) = !d.MergeWaits ? (Face.Text, Theme.Dim) : first ? (Face.Strong, Theme.You) : (Face.Text, last ? Theme.Dim : Theme.Ink);
            where.Children.Add(Said(d.MergeNote[i], face, color));
        }
        if (d.Asked.Length > 0) where.Children.Add(Said(d.Asked, Face.Note, Theme.Dim));
        return d.MergeWaits ? new() { Child = where, Background = Theme.YouGround, CornerRadius = Radius.Control, Padding = new(14, 10, 14, 10) } : new() { Child = where };
    }

    /// <summary>What the lead suggests keeping in the project's shared context, and the way there: nothing is written before the person saves it there.</summary>
    private Border Suggestions(Delivery d)
    {
        var said = Parts.Column(6, Parts.Text(L.Text("负责人建议写入共享资料"), Face.NoteStrong));
        foreach (var line in d.Suggestions) said.Children.Add(Said($"· {line}", Face.Note));
        said.Children.Add(Said(L.Text("采纳后，之后在这个项目里做事的每个人都能看到。"), Face.Note, Theme.Faint));
        if (review.Place is null) said.Children.Add(Said(L.Text("这个项目已经不在了"), Face.Note, Theme.Faint));
        else
        {
            var take = Parts.Plain(L.Text("加入共享资料…"), () => _ = review.TakeSuggestions());
            take.HorizontalAlignment = HorizontalAlignment.Left;
            ToolTipService.SetToolTip(take, L.Text("打开共享资料，把这些内容加到末尾，确认后保存"));
            said.Children.Add(take);
        }
        return new() { Child = said, Background = Theme.Up2, CornerRadius = Radius.Field, Padding = new(12, 10, 12, 10) };
    }

    /// <summary>A team put together for this once, now that it proved itself: kept as a preset for the next.</summary>
    private StackPanel Keep() => Parts.Line(6, Parts.Text(L.Text("这支临时队伍以后还用？"), Face.Note, Theme.Faint), Parts.Link(L.Text("存为预设"), review.Keep));

    private MarkdownView Markdown(string text, Face? face = null)
    {
        var drawn = new MarkdownView(review.Record.Root.Services.Effects, face: face, beside: beside);
        drawn.Show(text);
        return drawn;
    }

    private static TextBlock Said(string text, Face face, Microsoft.UI.Xaml.Media.Brush? color = null)
    {
        var said = Parts.Text(text, face, color, wrap: true);
        said.IsTextSelectionEnabled = true;
        return said;
    }
}
