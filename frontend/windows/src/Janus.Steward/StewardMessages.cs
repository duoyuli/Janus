using Janus.Base;
using Janus.Design;
using Janus.Review;
using Janus.State;
using Janus.Wire;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;

namespace Janus.Steward;

/// <summary>How a message looks: the person's in a bubble at the right; a reply under the steward's name with what it did, to take back right there; what a task or a chat said back; a draft a routine wrote; a line of
/// Janus's own; the older conversation folded into one.</summary>
internal sealed class StewardMessages(StewardStore store, Beside beside)
{
    /// <summary>The summaries, and the replies' counts of what they looked at, the person opened.</summary>
    private readonly HashSet<string> opened = [];

    private readonly ShownViews shown = new(store, beside);

    /// <summary><paramref name="m"/> and, each by itself, what it did to work, the work it handed out and what work asks: those change on their own, and a card being answered stays as it is.</summary>
    public IEnumerable<Keyed> Rows(StewardMessage m, StewardView view)
    {
        yield return new(m.Id, (m.Words, m.Asked.Count > 0, view.Name), () => Of(m));
        foreach (var (act, i) in m.Acts.Select((a, i) => (a, i))) yield return Under($"{m.Id} act {i}", act, () => shown.Act($"{m.Id} act {i}", act));
        foreach (var work in m.Dispatched) yield return Under($"{m.Id} work {work.Id}", work, () => DispatchedCard.Of(store, work));
        foreach (var (asked, i) in m.Asked.Select((a, i) => (a, i)))
        {
            var card = asked.About(view.Cards);
            yield return Under($"{m.Id} asked {i}", (asked, card), () => asked.You && card is not null ? new RequestCard(store.Asks, card, diffs: card.Diffs) : shown.Asked(asked, asked.Face));
        }
    }

    /// <summary>Nearer to the message it is of than one message is to the next.</summary>
    private static Keyed Under(string key, object content, Func<FrameworkElement> make) => new(key, content, () =>
    {
        var part = make();
        part.Margin = new(0, -10, 0, 0);
        return part;
    });

    private FrameworkElement Of(StewardMessage m)
    {
        FrameworkElement drawn = m switch
        {
            { Kind: StewardMessageKind.Summary } => Summary(m),
            { News: { } news } => News(news, m.Asked.Count > 0),
            { Kind: StewardMessageKind.Brief or StewardMessageKind.Due or StewardMessageKind.Trouble or StewardMessageKind.Upgrade } => Notice(m),
            { Routine: var (n, title, when) } => Parts.Column(6, Draft(m.Id, n, title, when), RoutineParts.Draft(store, m.Text)),
            { Kind: StewardMessageKind.User } => Mine(m),
            _ => Reply(m),
        };
        if (m.At.Length > 0) ToolTipService.SetToolTip(drawn, m.At);
        return drawn;
    }

    /// <summary>Over a draft: when it was written and what it is, which opens it among the briefs while that is kept.</summary>
    private Grid Draft(string id, int? routine, string title, string when)
    {
        Button? open = null;
        if (routine is { } n) ToolTipService.SetToolTip(open = StewardParts.Link(title, $"{when} · {title}", () => store.ShowRoutine(n, id)), L.Text("打开这一份"));
        return Parts.Row(4, 2, StewardParts.Face(), Parts.Between($" {when} ·", Face.Note, Theme.Faint), (FrameworkElement?)open ?? Parts.Text(title, Face.Note, Theme.Dim));
    }

    private Flow? Pictures(StewardMessage m)
    {
        if (m.Images.Count == 0) return null;
        var pictures = new Flow();
        for (var i = 0; i < m.Images.Count; i++)
        {
            var url = m.Images[i];
            pictures.Children.Add(ImageFile.Thumb(() => store.Picture(url), L.Text($"第 {i + 1} 张图片"), 96));
        }
        return pictures;
    }

    private StackPanel? Files(StewardMessage m) => m.Files.Count == 0 ? null : Parts.Column(6, [.. m.Files.Select(FileLine)]);

    /// <summary>A file's name, which shows it in its folder while it is on this computer, how large it is, and what the service says of it.</summary>
    private StackPanel FileLine(StewardFile file)
    {
        FrameworkElement name = file.Path is { } path ? Parts.Link(file.Name, () => store.Root.Services.Effects.Reveal(path)) : Parts.Text(file.Name, Face.Note, Theme.Dim);
        ToolTipService.SetToolTip(name, file.Path is null ? file.Name : L.Text("在文件资源管理器中显示"));
        var line = new Flow { Across = 4, Down = 0, Children = { name } };
        if (file.Size is { } size) line.Children.Add(Parts.Text(size, Face.Fine, Theme.Faint));
        return Parts.Column(1, line, file.Note is { } note ? Parts.Text(note, Face.Fine, file.Ok ? Theme.Faint : Theme.You, wrap: true) : null);
    }

    private StackPanel Mine(StewardMessage m)
    {
        var words = StewardParts.Readable(m.Text);
        words.LineHeight = Reading.LineHeight;
        var ground = new Border
        {
            Child = Parts.Column(8, Pictures(m), m.Text.Length == 0 ? null : words, Files(m)), Background = Theme.Said, BorderBrush = Theme.Edge, BorderThickness = new(1), CornerRadius = Radius.Box, Padding = new(14, 9, 14, 9), MaxWidth = 560, Margin = new(60, 0, 0, 0),
            HorizontalAlignment = HorizontalAlignment.Right,
        };
        var (via, delivery) = (m.Via is { } from ? Parts.Text(L.Text($"来自{from}"), Face.Fine, Theme.Faint) : null, Delivery(m.Delivery));
        foreach (var line in new[] { via, delivery })
            if (line is not null) line.HorizontalAlignment = HorizontalAlignment.Right;
        return Parts.Column(3, ground, via, delivery);
    }

    private StackPanel Reply(StewardMessage m)
    {
        var words = m.Text.Length > 0 ? Markdown(m.Text) : null;
        var marks = new Flow { Across = 6 };
        foreach (var kept in m.Kept) marks.Children.Add(Kept(kept));
        foreach (var looked in m.Looked) marks.Children.Add(StewardParts.Mark(Parts.Text(looked, Face.Note, Theme.Dim)));
        if (m.Pages is var (line, help, pages))
        {
            var named = new Flow { Across = 2, Down = 0, Children = { Parts.Text(line, Face.Note, Theme.Dim) } };
            foreach (var page in pages) named.Children.Add(StewardParts.Page(store.Wiki, page));
            marks.Children.Add(StewardParts.Mark(named, help));
        }
        return Parts.Column(8, Parts.Line(8, StewardParts.Face(), Parts.Text(store.Name, Face.Note, Theme.Dim)), Pictures(m), words, marks.Children.Count == 0 ? null : marks,
            m.Calls is var (counted, calls) ? Counted(m.Id, counted, calls) : null, Delivery(m.Delivery), Files(m));
    }

    /// <summary>How often it looked at how things stand and was turned back, which opens to each: 「看进展 2 次」.</summary>
    private StackPanel Counted(string id, string line, Many<Shown.Act> calls) =>
        Fold($"{id} calls", line, () => Parts.Column(4, [.. calls.Select((act, i) => shown.Act($"{id} call {i}", act))]));

    private StackPanel Fold(string key, string line, Func<UIElement> inside) =>
        Parts.Fold(() => Parts.Text(line, Face.Note, Theme.Dim), line, opened.Contains(key), open => _ = open ? opened.Add(key) : opened.Remove(key), inside);

    /// <summary>Something it did while it answered, to take back where it stands.</summary>
    private Border Kept(StewardKept kept)
    {
        var line = Parts.Text(kept.Line, Face.Note, Theme.Dim, wrap: true);
        (line.MaxLines, line.TextTrimming) = (2, TextTrimming.CharacterEllipsis);
        if (kept.Undone) StewardParts.Struck(line);
        UIElement? end = kept.Undone ? Parts.Text(kept.Undo.Done, Face.Note, Theme.Faint)
            : kept.CanUndo ? StewardParts.Link(kept.Undo.Do, L.Text($"{kept.Undo.Do}：{kept.Line}"), () => store.Undo(kept.Id)) : null;
        // The whole of it where the line shows a part.
        return StewardParts.Mark(Parts.Row(6, 0, line, end), kept.Detail.Length > 0 ? kept.Detail : kept.Line);
    }

    private Button Open(HandedOff to, string words, string name) => Parts.Named(Parts.Link(words, () => store.Open(to)), name);

    /// <summary>A line Janus wrote without the model: the day's brief, a follow-up whose time came, trouble with Janus itself, or what an upgrade changed.</summary>
    private Grid Notice(StewardMessage m)
    {
        var waits = m.Kind is StewardMessageKind.Due or StewardMessageKind.Trouble;
        var symbol = m.Kind switch { StewardMessageKind.Due => Icon.Clock, StewardMessageKind.Trouble => Icon.Warning, StewardMessageKind.Upgrade => Icon.Info, _ => Icon.Files };
        var mark = Parts.Symbol(symbol, 13, waits ? Theme.You : Theme.Faint);
        (mark.VerticalAlignment, mark.Margin) = (VerticalAlignment.Top, new(0, 3, 0, 0));
        var words = StewardParts.Readable(m.Text, Face.Note, m.Kind is StewardMessageKind.Brief ? Theme.Faint : Theme.Ink);
        return m.Brief is var (id, open) ? Parts.Row(8, 3, mark, words, StewardParts.Link(open, L.Text($"{open}：{m.Text}"), () => store.ShowBrief(id)), null) : Parts.Row(8, 1, mark, words);
    }

    /// <param name="asks">What it is about is asked on a card right under it.</param>
    private StackPanel News(StewardNews news, bool asks)
    {
        var title = news.To is { } to ? Open(to, news.Title, news.Title) : null;
        if (title is not null) ToolTipService.SetToolTip(title, news.To!.Open);
        var head = Parts.Row(4, 1, Parts.Text(news.Head, Face.Note, Theme.Faint), title);
        if (asks && news.Words.Length == 0) return Parts.Column(2, head, Parts.Text(news.Source, Face.Note, Theme.Dim, wrap: true), Delivery(news.Delivery));
        return Parts.Column(6, head,
            Card(Parts.Column(4, Parts.Text(news.Source, Face.Strong, wrap: true), news.Words.Length == 0 ? null : news.Markdown ? Markdown(news.Words) : StewardParts.Readable(news.Words),
                news.To is { } page ? Open(page, page.Open, page.Open) : null, Delivery(news.Delivery))));
    }

    private StackPanel Summary(StewardMessage m) => Fold(m.Id, m.Line, () =>
        Card(Parts.Column(8, m.Detail.Length == 0 ? null : Parts.Text(m.Detail, Face.Note, Theme.Faint, wrap: true), Markdown(m.Text))));

    private MarkdownView Markdown(string text)
    {
        var words = new MarkdownView(store.Root.Services.Effects, beside: beside);
        words.Show(text);
        return words;
    }

    private static Border Card(UIElement inside) => new() { Child = inside, Background = Theme.Up, BorderBrush = Theme.Edge, BorderThickness = new(1), CornerRadius = Radius.Pane, Padding = new(16, 14, 16, 14) };

    private static TextBlock? Delivery(StewardDelivery? d) => d is null ? null : Parts.Text(d.Text, Face.Fine, d.Ok ? Theme.Faint : Theme.You, wrap: true);
}
