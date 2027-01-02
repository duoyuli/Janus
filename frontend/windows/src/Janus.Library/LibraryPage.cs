using Janus.Base;
using Janus.Design;
using Janus.State;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;

namespace Janus.Library;

/// <summary>What the person is looking at in the library, kept while its rows are made anew: the words searched for, and what is open.</summary>
internal sealed class Looking : Observable
{
    public string Query { get; set => Set(ref field, value.Trim()); } = "";

    /// <summary>The skills and servers unfolded, by id.</summary>
    public HashSet<string> Open { get; } = [];
}

/// <summary>Settings › 资源库: the skills and the MCP servers, a tab each. Everything in it is for everyone, reached on demand through one entry for skills (`janus-skill-router`) and one for servers
/// (`janus-mcp-router`), which the question mark explains. Each tab ends with 推荐.</summary>
public sealed partial class LibraryPage : View
{
    private readonly AppStore root;
    private readonly LibraryStore store;
    private readonly KeyedPanel body = new();
    private readonly Border tabs = new(), search = new() { Width = 220 }, how = new();
    private readonly Looking looking = new();
    private LibraryKind? kind;

    public LibraryPage(AppStore root, LibraryStore store)
    {
        (this.root, this.store) = (root, store);
        var about = Parts.Line(6, Parts.Text(L.Text("每个人都能用，用到时才读。改动从下一次开始生效。"), color: Theme.Dim, wrap: true), how);
        about.Margin = new(0, 12, 0, 12);
        Content = Parts.Page(L.Text("资源库"), Parts.Column(0, Parts.Row(12, 1, tabs, null, search), about, body));
        Watch(root, Draw, nameof(AppStore.LibraryKind));
        Watch(store, Draw, nameof(LibraryStore.Library));
        _ = store.Load();
    }

    private void Draw()
    {
        var now = root.LibraryKind;
        if (kind != now)
        {
            kind = now;
            looking.Query = "";
            var words = now == LibraryKind.Skill ? L.Text("搜索 Skill") : L.Text("搜索 MCP 服务器");
            search.Child = new TextField(words, "", q => looking.Query = q, words);
            how.Child = Parts.HowItWorks(L.Text("怎样用到资源库"), How(now));
        }
        tabs.Child = new Segmented<LibraryKind>(L.Text("资源类型"),
            [(LibraryKind.Skill, L.Text($"Skill {store.Items(LibraryKind.Skill).Count}")), (LibraryKind.Mcp, L.Text($"MCP {store.Items(LibraryKind.Mcp).Count}"))], now, k => root.LibraryKind = k);
        body.Show(store.Library.Value is null ? [new("reading", store.Library, () => Parts.Loaded(store.Library, root, store.Load, _ => new Border()))] : [
            now == LibraryKind.Skill ? new("skills", null, () => new SkillTab(root, store, looking)) : new("servers", null, () => new McpTab(root, store, looking)),
            new($"recommended {now}", null, () => new Recommended(store, looking, now)),
        ]);
    }

    private static string[] How(LibraryKind kind) => kind == LibraryKind.Skill ? [
        L.Text("Agent 只多看到一项 janus-skill-router，它列出有哪些 Skill、各自什么时候用。"),
        L.Text("用得上时才读那个 Skill 的完整说明，加得多也不占上下文。"),
        L.Text("Agent 靠描述找 Skill，描述里写清楚什么时候用。"),
    ] : [
        L.Text("Janus 自带的工具是 janus。你添加的 MCP 由 janus-mcp-router 转接，Agent 从那里查有哪些工具、调用它们，加得再多也只多这一个入口。"),
        L.Text("第一次用到时服务器才启动，一起做事的几个人共用一份，闲置 10 分钟后停下。"),
        L.Text("填的值只存在这台电脑上，不进数据库、记录和日志。"),
    ];
}

/// <summary>The MCP servers, and the way to add one.</summary>
internal sealed partial class McpTab : View
{
    private readonly AppStore root;
    private readonly LibraryStore store;
    private readonly Looking looking;
    private readonly KeyedPanel rows = new();

    public McpTab(AppStore root, LibraryStore store, Looking looking)
    {
        (this.root, this.store, this.looking) = (root, store, looking);
        var add = Parts.Plain(L.Text("添加服务器"), () => _ = store.EditMcp(null));
        add.Margin = new(0, 12, 0, 0);
        ToolTipService.SetToolTip(add, L.Text("填地址或命令，也能粘贴 .mcp.json"));
        Content = Parts.Column(0, rows, add);
        Watch(store, Draw, nameof(LibraryStore.Library));
        Watch(looking, Draw);
    }

    private void Draw()
    {
        var servers = store.Items(LibraryKind.Mcp);
        List<Keyed> shown = [.. servers.Where(s => LibraryStore.Found(s, looking.Query)).Select(s => new Keyed(s["id"].Str, s, () =>
        {
            var edit = Parts.Named(Parts.Plain(L.Text("编辑"), () => _ = store.EditMcp(s)), L.Text($"编辑 {s["name"].Str}"));
            return new LibraryRow(root, store, looking, s, edit);
        }))];
        if (shown.Count == 0) shown.Add(new("none", servers.Count, () => Parts.Empty(servers.Count == 0 ? L.Text("还没有 MCP 服务器") : L.Text("没有匹配的 MCP 服务器"))));
        rows.Show(shown);
    }
}
