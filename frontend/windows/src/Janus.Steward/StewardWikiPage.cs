using Janus.Base;
using Janus.Design;
using Janus.State;
using Janus.Wire;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Documents;

namespace Janus.Steward;

/// <summary>The open page of the wiki as the server reads it: who changed it last, its summary and items by section (what the person wrote marked 「你」, each source a number to open, links to other pages), what the
/// steward suggests on it, the follow-ups about it, the pages that name it, and its history with the last change to undo.</summary>
internal sealed partial class StewardWikiPage : View
{
    private readonly StewardStore store;
    private readonly WikiStore wiki;
    private readonly KeyedPanel rows = new() { Spacing = 14 };
    /// <summary>The page whose history is open.</summary>
    private string? history;

    public StewardWikiPage(StewardStore store)
    {
        (this.store, wiki) = (store, store.Wiki);
        Content = rows;
        Watch(wiki, Draw);
    }

    private void Draw()
    {
        if (wiki.Name != history) history = null;
        rows.Show(wiki.Name is null ? [new("none", null, () => Parts.Empty(L.Text("在左边选一页看")))]
            : wiki.Page is { } page ? Rows(page) : [new("reading", wiki.Read, () => Parts.Loaded(wiki.Read, wiki.Root, wiki.Load, _ => new Border()))]);
    }

    private IEnumerable<Keyed> Rows(WikiPage page)
    {
        var name = page.Name;
        yield return new("title " + name, (page.Title, page.Facts, page.Private), () => Title(page));
        yield return new("acts " + name, (page, history), () => Acts(page));
        if (history == name) yield return new("history " + name, page.History, () => Changes(page));
        if (page.Tidy is { } tidy) yield return new("tidy", tidy, () => new Border { Child = Parts.Text(tidy, Face.Note, wrap: true), Background = Theme.Alarm, BorderBrush = Theme.Edge, BorderThickness = new(1), CornerRadius = Radius.Control, Padding = new(10, 8, 10, 8) });
        if (page.Summary is { } summary) yield return new("summary " + name, summary, () => Words(summary));
        for (var i = 0; i < page.Sections.Count; i++)
        {
            var section = page.Sections[i];
            yield return new($"section {i} {name}", section, () => Section(section));
        }
        // On the person's own page: what chats and tasks are told of it.
        if (page.AboutYou is { } about)
            yield return new("about", about, () => Parts.Column(4, Parts.Text(about, Face.Note, Theme.Dim, wrap: true),
                Aligned(Parts.Named(Parts.Link(L.Text("在设置里改"), () => store.Root.OpenSettings(SettingsSection.StewardPrivacy)), L.Text("在设置里改带给 Agent 的内容")))));
        foreach (var s in page.Suggestions) yield return new("suggestion " + s.Id, s, () => new SuggestionCard(store, s, onItsPage: true));
        if (page.FollowUps.Count > 0)
            yield return new("follow-ups", page.FollowUps, () => Parts.Column(4, [Parts.Heading(Parts.Text(L.Text("相关的跟进"), Face.Strong)), .. page.FollowUps.Select(f => Lines.Two(f.Text, f.At))]));
        if (page.Backlinks.Count > 0)
            yield return new("backlinks", page.Backlinks, () =>
            {
                var named = new Flow { Across = 2, Children = { Parts.Text(L.Text("提到这一页的："), Face.Note, Theme.Faint) } };
                foreach (var b in page.Backlinks) named.Children.Add(StewardParts.Page(wiki, b));
                return named;
            });
        yield return new("note", page.Note, () => Parts.Text(page.Note, Face.Note, Theme.Faint, wrap: true));
    }

    private static StackPanel Title(WikiPage page)
    {
        var title = Parts.Heading(StewardParts.Readable(page.Title, Face.PaneTitle));
        FontIcon? locked = null;
        if (page.Private)
        {
            locked = Parts.Named(Parts.Symbol(Icon.Lock, 13, Theme.Faint), L.Text("私有页"));
            ToolTipService.SetToolTip(locked, L.Text("私有页"));
        }
        var line = Parts.Row(6, 0, title, locked);
        line.HorizontalAlignment = HorizontalAlignment.Left;
        return Parts.Column(4, line, Parts.Text(page.Facts, Face.Note, Theme.Faint, wrap: true));
    }

    private Flow Acts(WikiPage page)
    {
        var edit = Parts.Plain(L.Text("修改"), () => store.Root.Show(new WikiSheet(page)));
        ToolTipService.SetToolTip(edit, L.Text("改这一页的 Markdown"));
        var open = history == page.Name;
        var past = Parts.Plain(L.Text("历史"), () =>
        {
            history = open ? null : page.Name;
            Draw();
        });
        AutomationProperties.SetItemStatus(past, open ? L.Text("已展开") : L.Text("已收起"));
        var obsidian = Parts.Plain("Obsidian", () => wiki.Obsidian(page));
        ToolTipService.SetToolTip(obsidian, L.Text("在 Obsidian 中打开"));
        var more = Menus.More(L.Text("这一页的操作"), () =>
        [
            Menus.Item(L.Text("在文件资源管理器中显示"), () => store.Root.Services.Effects.Reveal(page.Path)),
            Menus.Item(L.Text("删除这一页…"), () => _ = wiki.Delete(page), destroys: true),
        ]);
        return new() { Across = 6, Children = { edit, past, obsidian, more } };
    }

    private StackPanel Changes(WikiPage page) => Parts.Column(0, [.. page.History.Select(h =>
    {
        var undo = h.CanUndo ? StewardParts.Link(L.Text("撤销"), L.Text($"撤销：{h.Line}"), () => wiki.Undo(page, h)) : null;
        if (undo is not null) ToolTipService.SetToolTip(undo, L.Text("撤销这次修改"));
        return Lines.Line(null, Lines.Two(h.Line, $"{h.Who} · {h.At}"), undo);
    })]);

    private StackPanel Section(WikiSection section)
    {
        var column = Parts.Column(6, section.Heading.Length == 0 ? null : Parts.Heading(Parts.Text(section.Heading, Face.Strong, wrap: true)));
        foreach (var item in section.Items)
        {
            var dot = Parts.Text("·", color: Theme.Faint);
            dot.VerticalAlignment = VerticalAlignment.Top;
            column.Children.Add(Parts.Row(8, 1, dot, Words(item)));
        }
        foreach (var note in section.Notes) column.Children.Add(StewardParts.Readable(note));
        return column;
    }

    /// <summary>Words of the page, then whether the person wrote them and what they rest on.</summary>
    private Grid Words(WikiItem item)
    {
        var words = StewardParts.Readable("");
        words.VerticalAlignment = VerticalAlignment.Top;
        foreach (var part in item.Words)
        {
            var run = new Run { Text = part.Text };
            if (part.Page is not { } page)
            {
                words.Inlines.Add(run);
                continue;
            }
            var link = new Hyperlink { Inlines = { run }, Foreground = Theme.Ink };
            link.Click += (_, _) => _ = wiki.Open(page);
            words.Inlines.Add(link);
        }
        Border? mine = null;
        if (item.Mine)
        {
            mine = Parts.Tag(L.Text("你"));
            ToolTipService.SetToolTip(mine, L.Text("你写的，管家不会改"));
        }
        // Not wider than a few numbers: the words need the room.
        var refs = item.Refs.Count == 0 ? null : new Flow { Across = 1, Down = 0, MaxWidth = 60 };
        foreach (var r in item.Refs) refs!.Children.Add(Source(r));
        foreach (var end in new FrameworkElement?[] { mine, refs })
            if (end is not null) end.VerticalAlignment = VerticalAlignment.Top;
        var line = Parts.Row(6, 0, words, mine, refs);
        line.HorizontalAlignment = HorizontalAlignment.Left;
        return line;
    }

    /// <summary>A source, as its number through the page; a click shows the words, where they came from and when.</summary>
    private static Button Source(WikiRef source)
    {
        var button = Parts.Bare(Parts.Text($"{source.N}", Face.Fine, Theme.Faint), L.Text($"出处 {source.N}"), () => { });
        button.Padding = new(4, 1, 4, 2);
        ToolTipService.SetToolTip(button, source.Quote);
        return Popover.Under(button, 320, _ =>
        {
            var said = Parts.Column(6, source.Title.Length == 0 ? null : Parts.Text(source.Title, Face.Strong, wrap: true), StewardParts.Readable(source.Quote),
                source.From.Length == 0 ? null : Parts.Text(source.From, Face.Note, Theme.Faint, wrap: true));
            said.Padding = new(10);
            return said;
        });
    }

    private static Button Aligned(Button link)
    {
        link.Margin = new(-4, 0, 0, 0);
        return link;
    }
}

/// <summary>「改「…」」: the whole Markdown of a page, as Obsidian would show it. It is saved over the text it was begun from; the server says when the page changed meanwhile, and what is written stays here.</summary>
public sealed partial class WikiEditor : SheetFrame
{
    public WikiEditor(StewardStore store, WikiPage page) : this(store, page, new()) { }

    private WikiEditor(StewardStore store, WikiPage page, Draft draft) : base(store.Root, L.Text($"改「{page.Title}」"), L.Text("保存"),
        async () => { if (await store.Wiki.Save(page, draft.Text)) store.Root.CloseSheet(); }, Format.Tilde(page.Path), width: 720)
    {
        draft.Text = page.Text;
        void Wrote(string text)
        {
            draft.Text = text;
            Dirty = text != page.Text;
            Blocked = Dirty ? null : L.Text("还没有改动");
        }
        Form = new TextField(L.Text("这一页的 Markdown"), page.Text, Wrote, lines: 360, mono: true);
        Wrote(page.Text);
    }

    private sealed class Draft
    {
        public string Text { get; set; } = "";
    }
}
