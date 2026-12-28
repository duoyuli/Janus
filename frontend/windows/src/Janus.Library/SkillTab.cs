using Janus.Base;
using Janus.Design;
using Janus.State;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Windows.ApplicationModel.DataTransfer;

namespace Janus.Library;

/// <summary>The library's skills: how the GitHub sources keep up, once there are any; then only choosing skills: the ways to add one (a GitHub link pasted or dropped, a folder, the editor), and the
/// skills under where they came from.</summary>
internal sealed partial class SkillTab : View
{
    /// <summary>Groups up to this size start open; bigger ones start folded.</summary>
    private const int OpenByDefault = 12;

    private readonly AppStore root;
    private readonly LibraryStore store;
    private readonly SkillImports adding;
    private readonly Looking looking;
    private readonly KeyedPanel keeping = new(), groups = new();
    private readonly TextField link;
    private readonly Button import, folder;
    private readonly Border offered = new() { Margin = new(0, 12, 0, 0) };
    /// <summary>Groups opened or closed by hand; the rest follow <see cref="OpenByDefault"/>.</summary>
    private readonly Dictionary<string, bool> turned = [];
    private Json? looked;

    public SkillTab(AppStore root, LibraryStore store, Looking looking)
    {
        (this.root, this.store, adding, this.looking) = (root, store, store.Adding, looking);
        link = new(L.Text("GitHub 链接"), adding.Link, l => adding.Link = l, L.Text("粘贴 GitHub 链接：仓库，或其中一个目录"), enter: Fetch);
        import = Parts.Primary(L.Text("导入"), Fetch);
        folder = Parts.Plain(L.Text("从文件夹导入"), () => _ = adding.Scan());
        var line = Parts.Row(8, 0, link, import);
        ToolTipService.SetToolTip(line, L.Text("只读取仓库、列出其中的 Skill，不执行任何文件。看过再选要导入的。"));
        var ways = Parts.Line(8, folder, Parts.Plain(L.Text("新建 Skill"), () => root.Show(new SkillSheet(new()))));
        ways.Margin = new(0, 8, 0, 0);
        Content = new Grid { Background = Theme.Clear, AllowDrop = true, Children = { Parts.Column(0, keeping, line, ways, offered, groups) } };
        DragOver += (_, e) => { if (!adding.Fetching && Brought.Has(e.DataView, StandardDataFormats.WebLink)) e.AcceptedOperation = DataPackageOperation.Copy; };
        Drop += async (_, e) =>
        {
            if (adding.Fetching || !Brought.Has(e.DataView, StandardDataFormats.WebLink)) return;
            if (await Brought.Dropped(e, root.Services.Effects, async data => (await data.GetWebLinkAsync()).AbsoluteUri) is not { } dropped) return;
            adding.Link = dropped;
            Fetch();
        };
        Watch(store, Draw, nameof(LibraryStore.Library), nameof(LibraryStore.Busy));
        Watch(looking, Draw);
        Watch(adding, DrawAdding, nameof(SkillImports.Link), nameof(SkillImports.Fetching), nameof(SkillImports.Copying), nameof(SkillImports.Folder));
        Watch(adding, Draw, nameof(SkillImports.Choosing));
    }

    private void Fetch() => _ = adding.Fetch();

    private void DrawAdding()
    {
        link.Show(adding.Link);
        link.Takes = !adding.Fetching;
        Parts.Work(import, adding.Fetching, adding.Fetching ? L.Text("正在拉取…") : L.Text("导入"));
        if (string.IsNullOrWhiteSpace(adding.Link)) import.IsEnabled = false;
        folder.IsEnabled = !adding.Copying;
        if (adding.Folder == looked) return;
        looked = adding.Folder;
        offered.Child = looked is not { } from ? null : Parts.Inset(Parts.Column(8,
            Parts.Row(8, 0, Parts.Text(from["path"].Str, Face.MonoText), Parts.Link(L.Text("取消"), adding.LeaveFolder)),
            new OfferList(adding, "", from["offers"], from["imported"], from["warnings"], adding.ImportFolder)));
    }

    private void Draw()
    {
        keeping.Show(store.Sources.Count == 0 ? [] : [new("keeping", (store.AutoUpdate, store.Outdated, store.Busy.Contains(LibraryStore.Checking)), Keeping)]);
        var all = store.Groups;
        List<Keyed> shown = [.. all.Where(g => looking.Query.Length == 0 || g.Skills.Any(Found)).Select(g => new Keyed(g.Key, (g, store.Source(g.Of), IsOpen(g), looking.Query, store.Busy.Contains(g.Of), adding.Choosing(g.Of)), () => Group(g)))];
        if (shown.Count == 0) shown.Add(new("none", all.Count, () => Parts.Empty(all.Count == 0 ? L.Text("还没有 Skill。粘贴一个 GitHub 链接，或者从下面的推荐里挑。") : L.Text("没有匹配的 Skill"))));
        groups.Show(shown);
    }

    private bool Found(Json skill) => LibraryStore.Found(skill, looking.Query);

    private bool IsOpen(SkillGroup g) => looking.Query.Length > 0 || (turned.TryGetValue(g.Key, out var open) ? open : adding.Choosing(g.Of) || g.Skills.Count <= OpenByDefault);

    /// <summary>Whether the sources update on their own, and looking for updates now.</summary>
    private Border Keeping()
    {
        var title = L.Text("自动更新 GitHub 来源");
        var (outdated, checking) = (store.Outdated, store.Busy.Contains(LibraryStore.Checking));
        var check = Parts.Plain(L.Text("检查更新"), () => _ = store.Check());
        Parts.Work(check, checking, checking ? L.Text("正在检查…") : L.Text("检查更新"));
        var row = Parts.Setting(title, L.Text("每 6 小时检查一次。关着时只提示有更新，由你来更新"), Parts.Line(8,
            outdated.Count > 1 ? Parts.Plain(L.Text($"更新全部 {outdated.Count} 个来源"), () => _ = store.Update(outdated)) : null, check, new Switch(title, store.AutoUpdate, on => _ = store.SetAutoUpdate(on))));
        row.Margin = new(0, 0, 0, 20);
        return row;
    }

    /// <summary>One place skills came from, with its skills; a GitHub source also with its updates and the skills still to import.</summary>
    private StackPanel Group(SkillGroup g)
    {
        var (open, source) = (IsOpen(g), g.From == SkillGroup.Kind.Source ? store.Source(g.Of) : null);
        var title = g.From switch { SkillGroup.Kind.Source => source!["name"].Str, SkillGroup.Kind.Folder => g.Of, _ => L.Text("在 Janus 里新建的") };
        var head = Parts.Row(8, 0, Parts.FoldLine(Parts.Row(8, 0, Parts.Heading(Parts.Text(title, Face.PaneTitle)), Parts.Text($"{g.Skills.Count}", Face.Note, Theme.Faint)), title, open, () =>
        {
            turned[g.Key] = !open;
            Draw();
        }), source is null ? null : Actions(source, g.Skills.Count == 0));
        head.MinHeight = 30;
        var block = Parts.Column(0, head);
        block.Margin = new(0, 34, 0, 0);
        if (source is not null && Problem.Of(source["problem"]) is { } problem)
        {
            var note = ProblemView.Note(problem, root, () => store.Update([g.Of]), here: "library");
            note.Margin = new(0, 8, 0, 8);
            block.Children.Add(note);
        }
        if (!open) return block;
        foreach (var skill in g.Skills.Where(Found))
            block.Children.Add(new LibraryRow(root, store, looking, skill, Parts.Symbol(Icon.Close, L.Text($"移除 {skill["name"].Str}"), () => _ = store.Remove(skill), size: 11)));
        if (source is not null && source["pending"].Array.Count > 0) block.Children.Add(Pending(source));
        return block;
    }

    private StackPanel Actions(Json source, bool empty)
    {
        var (id, name) = (source["id"].Str, source["name"].Str);
        var line = Parts.Line(8);
        if (store.Busy.Contains(id)) line.Children.Add(Parts.Reading(L.Text("正在拉取…")));
        else if (source["updateAvailable"].Truthy)
        {
            line.Children.Add(Parts.Text(L.Text("有更新"), Face.Note, Theme.Dim));
            line.Children.Add(Parts.Named(Parts.Plain(L.Text("更新这个来源"), () => _ = store.Update([id])), L.Text($"更新 {name}")));
        }
        line.Children.Add(Menus.More(L.Text($"{name} 的更多操作"), () => Menu(source, empty)));
        if (source["caption"].Truthy) ToolTipService.SetToolTip(line, source["caption"].Str);
        return line;
    }

    private IEnumerable<MenuFlyoutItemBase> Menu(Json source, bool empty)
    {
        if (Uri.TryCreate(source["url"].Str, UriKind.Absolute, out var url)) yield return Menus.Item(L.Text("打开仓库"), () => root.Services.Effects.Open(url));
        yield return Menus.Item(L.Text("删除来源…"), () => _ = store.RemoveSource(source), destroys: true, enabled: empty);
        if (!empty) yield return Menus.Item(L.Text("还有从它导入的 Skill 时不能删除"), () => { }, enabled: false);
    }

    /// <summary>The skills a source offers that are not in the library, to pick from.</summary>
    private StackPanel Pending(Json source)
    {
        var (id, rest) = (source["id"].Str, source["pending"]);
        var choosing = adding.Choosing(id);
        var column = Parts.Column(8, Parts.Link(choosing ? L.Text("收起未导入的 Skill") : L.Text($"还有 {rest.Array.Count} 个没导入"), () => adding.Choose(id, !choosing)));
        column.Margin = new(-4, 10, 0, 0);
        if (choosing) column.Children.Add(Parts.Inset(new OfferList(adding, id, rest, Json.Null, source["warnings"], () => adding.Import(id))));
        return column;
    }
}

/// <summary>The skills a folder or a repository offers, to choose from: those imported already, by path, and what reading it warned of.</summary>
internal sealed partial class OfferList : View
{
    private readonly SkillImports adding;
    private readonly string id;
    private readonly List<(string Path, CheckBox Box)> open = [];
    private readonly Button take, all;
    private bool showing;

    public OfferList(SkillImports adding, string id, Json offers, Json imported, Json warnings, Func<Task> import)
    {
        (this.adding, this.id) = (adding, id);
        var column = Parts.Column(8);
        foreach (var offer in offers.Array)
        {
            var path = offer["path"].Str;
            var had = imported.Array.FirstOrDefault(i => i["path"].Str == path);
            var said = had is null ? null : Parts.Text(had["name"].Str == offer["name"].Str ? L.Text("已导入") : L.Text($"已导入为 {had["name"].Str}"), Face.Note, Theme.Faint);
            var about = Parts.Text(string.Join(" · ", new[] { offer["description"].Str, path }.Where(s => s.Length > 0)), Face.Note, Theme.Faint, wrap: true);
            (about.MaxLines, about.TextTrimming) = (2, TextTrimming.CharacterEllipsis);
            var box = Parts.Named(new CheckBox { Content = Parts.Column(1, Parts.Line(6, Parts.Text(offer["name"].Str, Face.MonoText), said), about), IsChecked = had is not null, IsEnabled = had is null }, offer["name"].Str);
            column.Children.Add(box);
            if (had is not null) continue;
            open.Add((path, box));
            void Turned(object sender, RoutedEventArgs e) { if (!showing) adding.Pick(id, [path], box.IsChecked == true); }
            box.Checked += Turned;
            box.Unchecked += Turned;
        }
        foreach (var warning in warnings.Strings) column.Children.Add(Parts.Text(L.CatalogText(warning), Face.Note, Theme.You, wrap: true));
        all = Parts.Link("", () => adding.Pick(id, open.Select(o => o.Path), Chosen < open.Count));
        take = Parts.Primary("", () => _ = import());
        if (open.Count > 0) column.Children.Add(Parts.Row(8, 1, all, null, take));
        Content = column;
        Watch(adding, Draw, nameof(SkillImports.Picked), nameof(SkillImports.Copying));
    }

    private int Chosen => open.Count(o => adding.Picked(id, o.Path));

    private void Draw()
    {
        showing = true;
        foreach (var (path, box) in open) box.IsChecked = adding.Picked(id, path);
        showing = false;
        var (words, count) = (Chosen == open.Count ? L.Text("全不选") : L.Text("全选"), L.Text($"导入 {Chosen} 个"));
        Parts.Named(all, words).Content = Parts.Text(words, Face.Note, Theme.Dim);
        Parts.Named(take, count).Content = count;
        take.IsEnabled = Chosen > 0 && !adding.Copying;
    }
}
