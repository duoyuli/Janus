using Janus.Base;
using Janus.Design;
using Janus.State;
using Janus.Wire;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Shapes;

namespace Janus.Steward;

/// <summary>Wiki: a field to find a page, a new page, a look over what came in now; the pages at the left (the person's own first, the others by kind) and the open one beside them; under them where the
/// files are. A suggestion on what the person wrote is on its page, with a line here until that is open.</summary>
internal sealed partial class StewardWiki : View
{
    private readonly StewardStore store;
    private readonly WikiStore wiki;
    private readonly KeyedPanel organize = new(), notes = new(), pages = new() { Spacing = 1 }, foot = new() { Margin = new(0, 20, 0, 0) };
    private readonly TextBlock empty = Parts.Empty("");
    private readonly Grid body;
    /// <summary>The kinds whose rest the person opened past the first few.</summary>
    private readonly HashSet<string> unfolded = [];
    private string query = "";
    private bool began;

    public StewardWiki(StewardStore store)
    {
        (this.store, wiki) = (store, store.Wiki);
        var find = new TextField(L.Text("在 Wiki 里找"), "", typed =>
        {
            query = typed;
            Draw();
        }, L.Text("在 Wiki 里找"));
        var add = Popover.Under(Parts.Plain(L.Text("新建页"), () => { }), 320, close => new NewWikiPage(store, close));
        foreach (var button in new FrameworkElement[] { add, organize }) button.VerticalAlignment = VerticalAlignment.Center;
        var page = new StewardWikiPage(store);
        Grid.SetColumn(page, 1);
        body = new() { ColumnSpacing = 18, ColumnDefinitions = { new() { Width = new(128) }, new() }, Children = { pages, page } };
        pages.VerticalAlignment = VerticalAlignment.Top;
        var bar = Parts.Row(8, 0, find, add, organize);
        bar.Margin = new(0, 0, 0, 12);
        Content = Parts.Column(0, bar, notes, empty, body, foot);
        Watch(store, Draw, nameof(StewardStore.Read));
        Watch(wiki, Draw, nameof(WikiStore.Name));
    }

    private void Draw()
    {
        if (store.View?.Wiki is not { } view) return;
        if (!began && wiki.Name is null && view.Me is { } me) _ = wiki.Open(me.Name);
        began = true;
        organize.Show(view.Organize is var (label, busy) ? [new("organize", (label, busy), () =>
        {
            Button now = null!;
            now = Parts.Plain(label, () => _ = StewardParts.Once(now, wiki.Organize));
            now.IsEnabled = !busy;
            return now;
        })] : []);
        organize.Visibility = view.Organize is null ? Visibility.Collapsed : Visibility.Visible;
        notes.Show(Notes(view));
        (empty.Text, empty.Visibility) = (view.Empty ?? "", view.Empty is null ? Visibility.Collapsed : Visibility.Visible);
        body.Visibility = view.Empty is null ? Visibility.Visible : Visibility.Collapsed;
        pages.Show(Pages(view));
        foot.Show([new("foot", (view.Line, view.Remote?.Line, view.Path), () => Foot(view))]);
    }

    private IEnumerable<Keyed> Notes(WikiView view)
    {
        if (view.Failure is { } failure) yield return new("failure", failure, () => Over(ProblemView.Note(failure, store.Root)));
        // What only the person can settle about the sync is asked here too, where its pages are.
        if (view.Remote is { } remote)
            foreach (var note in WikiSync.Notes(remote, wiki)) yield return note with { Make = () => Over((FrameworkElement)note.Make()) };
        Many<WikiSuggestion> waiting = [.. view.Suggestions.Where(s => s.Page != wiki.Name)];
        if (waiting.Count == 0) yield break;
        yield return new("waiting", waiting, () =>
        {
            var lines = Parts.Column(0, Lines.Title(L.Text("要你看一眼的"), waiting.Count));
            foreach (var s in waiting) lines.Children.Add(Lines.Line(null, Lines.Two(s.Title, s.Line), label: L.Text($"{s.Title}：{s.Line}"), click: () => _ = wiki.Open(s.Page)));
            return Over(lines);
        });
    }

    private IEnumerable<Keyed> Pages(WikiView view)
    {
        var none = true;
        if (view.Me is { } me && WikiView.Matches(me, query))
        {
            none = false;
            yield return Row(me);
        }
        foreach (var g in view.Groups)
        {
            var whole = unfolded.Contains(g.Kind);
            var listed = g.Listed(query, whole);
            if (listed.Count == 0) continue;
            none = false;
            yield return new("kind " + g.Kind, (g.Label, g.Count), () =>
            {
                var head = Parts.Heading(Parts.Text($"{g.Label} {g.Count}", Face.Note, Theme.Faint));
                head.Margin = new(8, 10, 8, 2);
                return head;
            });
            foreach (var row in listed) yield return Row(row);
            if (whole || g.More is not { } more || query.Trim().Length > 0) continue;
            yield return new("more " + g.Kind, more, () => Parts.Named(Parts.Link(more, () =>
            {
                unfolded.Add(g.Kind);
                Draw();
                // The first of those that came has the keyboard, in the place of the button.
                (pages.Of("page " + g.Listed("", true)[listed.Count].Name) as Button)?.Focus(FocusState.Programmatic);
            }), L.Text($"{g.Label}：{more}")));
        }
        if (none && view.Empty is null) yield return new("none", null, () => Parts.Text(L.Text("没有这样的页"), Face.Note, Theme.Faint, wrap: true));
    }

    /// <summary>A page: its name, a dot when the steward changed it since the person last opened it.</summary>
    private Keyed Row(WikiRow row)
    {
        var on = wiki.Name == row.Name;
        return new("page " + row.Name, (row, on), () =>
        {
            FontIcon? locked = null;
            if (row.Private) ToolTipService.SetToolTip(locked = Parts.Symbol(Icon.Lock, 11, Theme.Faint), L.Text("私有页"));
            var dot = row.Unseen ? new Ellipse { Width = 6, Height = 6, Fill = Theme.Accent, VerticalAlignment = VerticalAlignment.Center } : null;
            var line = Parts.Row(5, 0, Parts.Text(row.Title), locked, dot);
            var button = Parts.Entry(line, row.Title, on, () => _ = wiki.Open(row.Name));
            (line.Padding, line.MinHeight) = (new(8, 0, 8, 0), 28);
            var says = string.Join(L.Text("，"), new[] { row.Private ? L.Text("私有页") : "", row.Unseen ? L.Text("管家改过，你还没看") : "" }.Where(s => s.Length > 0));
            AutomationProperties.SetHelpText(button, says);
            ToolTipService.SetToolTip(button, says.Length == 0 ? row.Title : L.Text($"{row.Title}，{says}"));
            return button;
        });
    }

    private StackPanel Foot(WikiView view)
    {
        var settings = Parts.Link(L.Text("在设置里改"), () => store.Root.OpenSettings(SettingsSection.StewardWiki));
        ToolTipService.SetToolTip(settings, L.Text("多久归纳一次、几点回看、同步到哪个仓库"));
        TextBlock? Said(string? line) => string.IsNullOrEmpty(line) ? null : Parts.Text(line, Face.Note, Theme.Faint, wrap: true);
        return Parts.Column(4, Said(view.Line), Said(view.Remote?.Line), new Flow
        {
            Margin = new(-4, 0, 0, 0),
            Children = { Parts.Named(Parts.Link(L.Text("在文件资源管理器中显示"), () => store.Root.Services.Effects.Reveal(view.Path)), L.Text("在文件资源管理器中显示 Wiki 的文件夹")), settings },
        });
    }

    private static T Over<T>(T part) where T : FrameworkElement
    {
        part.Margin = new(0, 0, 0, 16);
        return part;
    }
}

/// <summary>A page to start: its kind and its name.</summary>
internal sealed partial class NewWikiPage : UserControl
{
    public NewWikiPage(StewardStore store, Action close)
    {
        IsTabStop = false;
        var kinds = store.View?.Wiki.Kinds ?? [];
        var (kind, name) = (kinds.Count > 0 ? kinds[0].Id : "", "");
        Button create = null!;
        async Task Make()
        {
            if (await store.Wiki.Create(name, kind)) close();
        }
        void Go()
        {
            if (create.IsEnabled) _ = StewardParts.Once(create, Make);
        }
        create = Parts.Primary(L.Text("创建"), Go);
        create.IsEnabled = false;
        var ends = Parts.Line(8, Parts.Plain(L.Text("取消"), close), create);
        ends.HorizontalAlignment = HorizontalAlignment.Right;
        var column = Parts.Column(12,
            Parts.FormField(L.Text("类型"), new ChoiceField(L.Text("类型"), [.. kinds.Select(k => new Option(k.Id, k.Label))], kind, to => kind = to)),
            Parts.FormField(L.Text("页名"), new TextField(L.Text("页名"), "", typed =>
            {
                name = typed;
                create.IsEnabled = name.Trim().Length > 0 && kind.Length > 0;
            }, L.Text("页名，比如 某个项目"), enter: Go)), ends);
        column.Padding = new(12);
        Content = column;
    }
}
