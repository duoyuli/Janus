using Janus.Base;
using Janus.Design;
using Janus.State;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;

namespace Janus.Library;

/// <summary>A skill written in Janus: name, when to use it and how, when new; the whole SKILL.md when edited.</summary>
public sealed partial class SkillEditor : SheetFrame
{
    public SkillEditor(AppStore root, LibraryStore store, SkillDraft draft) : base(root, draft.Id.Length > 0 ? L.Text("编辑 Skill") : L.Text("新建 Skill"), L.Text("保存"), async () =>
    {
        if (await store.SaveSkill(draft)) root.CloseSheet();
    }, width: 640)
    {
        var editing = draft.Id.Length > 0;
        var how = editing ? "SKILL.md" : L.Text("怎么做");
        Form = Parts.Column(18,
            Parts.FormField(L.Text("名称"), new TextField(L.Text("名称"), draft.Name, now => draft.Name = now, "release-notes", mono: true), L.Text("小写字母、数字和 -")),
            editing ? null : Parts.FormField(L.Text("什么时候用"), new TextField(L.Text("什么时候用"), draft.Description, now => draft.Description = now, L.Text("例如：写发布说明时使用")), L.Text("Agent 靠这一句决定要不要读它。")),
            Parts.FormField(how, new TextField(how, draft.Content, now => draft.Content = now, lines: 240, mono: true), editing ? L.Text("名称以上面填的为准。") : ""));
        Watch(draft, () => (Dirty, Blocked) = (draft.Dirty, string.IsNullOrWhiteSpace(draft.Name) ? L.Text("先填写名称") : null));
    }
}

/// <summary>A skill's SKILL.md, to read.</summary>
public sealed partial class SkillReader : SheetFrame
{
    public SkillReader(AppStore root, SkillTextSheet skill) : base(root, skill.Name, L.Text("关闭"), () =>
    {
        root.CloseSheet();
        return Task.CompletedTask;
    }, "SKILL.md", width: 760)
    {
        var text = new MarkdownView(root.Services.Effects);
        text.Show(skill.Markdown);
        Form = text;
        OnlyReads();
    }
}

/// <summary>
/// Adding or changing an MCP server. The server is a form or, switched at the top, the same server as JSON in Claude Code's `.mcp.json` shape: a valid edit there is the form's at once, and one that
/// isn't keeps the editor from going back to the form or saving. What the server is for stays below either. A new server's JSON may hold several servers (a README's `mcpServers`); saving adds them
/// all. A value saved before is not shown: it stays unless another is written (`McpEditing`).
/// </summary>
public sealed partial class McpEditor : SheetFrame
{
    private readonly McpEditing editing;
    private readonly Border fields = new();
    private readonly StackPanel vars = Parts.Column(6);
    private readonly TextBlock bad = Parts.Text("", Face.Note, Theme.Del, wrap: true), several = Parts.Text("", Face.Note, Theme.Dim, wrap: true), noForm = Parts.Text("", Face.Note, Theme.Dim, wrap: true);
    private readonly TextField about;
    private readonly StackPanel when;
    private TextField? json;
    private (McpEditing.View, string)? laid;
    private int pairs = -1;

    public McpEditor(AppStore root, LibraryStore store, McpEditing editing) : this(root, store, editing, new()) { }

    private McpEditor(AppStore root, LibraryStore store, McpEditing editing, Border ways)
        : base(root, editing.Draft["name"].Str is { Length: > 0 } name ? name : L.Text("添加 MCP 服务器"), L.Text("保存"), async () =>
        {
            if (await editing.Save()) root.CloseSheet();
        }, trail: ways, width: 640)
    {
        this.editing = editing;
        Segmented<McpEditing.View>? way = null;
        way = new(L.Text("编辑方式"), [(McpEditing.View.Form, L.Text("表单")), (McpEditing.View.Json, "JSON")], editing.Shown, async to =>
        {
            await editing.Show(to);
            way!.Show(editing.Shown);
        });
        ways.Child = way;
        about = new(L.Text("什么时候用"), editing.Draft["description"].Str, now => editing.Put("description", now), L.Text("例如：店里的数据库，只读"));
        when = Parts.FormField(L.Text("什么时候用"), about, L.Text("可以不填。Agent 靠它判断要不要用这个服务器。"));
        Form = Parts.Column(18, editing.Note.Length == 0 ? null : Parts.Inset(Parts.Text(editing.Note, Face.Note, Theme.Dim, wrap: true)), fields, when);
        if (editing.Item is { } item)
            Remove(L.Text("从资源库删除…"), async () =>
            {
                if (await store.Remove(item)) root.CloseSheet();
            });
        Watch(editing, Draw);
    }

    private void Draw()
    {
        var now = (editing.Shown, editing.Draft["transport"].Str);
        // JSON typed may change how it connects: only the form is laid for that.
        if (laid is not { } was || was.Item1 != now.Shown || now.Shown == McpEditing.View.Form && was != now)
        {
            (laid, pairs) = (now, -1);
            fields.Child = now.Shown == McpEditing.View.Json ? AsJson() : AsForm(now.Item2 == "stdio");
        }
        if (now.Shown == McpEditing.View.Form && editing.Vars.Count != pairs) Pairs();
        about.Show(editing.Draft["description"].Str);
        when.Visibility = editing.Several.Count == 0 ? Visibility.Visible : Visibility.Collapsed;
        json?.Invalid = editing.Bad.Length > 0;
        (bad.Text, bad.Visibility) = (editing.Bad, editing.Bad.Length > 0 ? Visibility.Visible : Visibility.Collapsed);
        (several.Text, several.Visibility) = (L.Text($"里面有 {editing.Several.Count} 个服务器：{string.Join(L.Text("、"), editing.Several)}。保存时全部添加，重名的自动加后缀。"), editing.Several.Count > 0 ? Visibility.Visible : Visibility.Collapsed);
        (noForm.Text, noForm.Visibility) = (editing.NoForm, editing.NoForm.Length > 0 ? Visibility.Visible : Visibility.Collapsed);
        Primary = editing.Several.Count == 0 ? L.Text("保存") : L.Text($"添加 {editing.Several.Count} 个服务器");
        (Dirty, Blocked) = (editing.Dirty, editing.Bad.Length > 0 ? editing.Bad : null);
    }

    private StackPanel AsForm(bool command)
    {
        var how = new Segmented<string>(L.Text("怎样连接"), [("stdio", L.Text("命令")), ("http", "HTTP"), ("sse", "SSE")], editing.Draft["transport"].Str, to => editing.Put("transport", to));
        var values = L.Text("值只存在这台电脑上，不进数据库、记录和日志。");
        return Parts.Column(18,
            Parts.FormField(L.Text("名称"), new TextField(L.Text("名称"), editing.Draft["name"].Str, now => editing.Put("name", now), L.Text("例如 github"), mono: true), L.Text("字母、数字、- 和 _。Agent 用这个名字称呼它。")),
            Parts.FormField(L.Text("怎样连接"), how),
            command ? Parts.FormField(L.Text("命令"), new TextField(L.Text("命令"), editing.Line, editing.TypeLine, "npx -y @modelcontextprotocol/server-github", mono: true), L.Text("像在终端里那样写，含空格的参数加引号。"))
                : Parts.FormField(L.Text("地址"), new TextField(L.Text("地址"), editing.Draft["url"].Str, now => editing.Put("url", now), "https://example.com/mcp", mono: true)),
            Parts.FormField(command ? L.Text("环境变量") : L.Text("请求头"), vars, values));
    }

    private StackPanel AsJson()
    {
        json = new("JSON", editing.Text, editing.TypeText, lines: 230, mono: true);
        foreach (var said in new[] { bad, several, noForm }) (said.Parent as Panel)?.Children.Remove(said);
        return Parts.Column(8, Parts.FormField("JSON", json, editing.Item is null ? L.Text("和 .mcp.json 的格式一样，也认 VS Code 的 servers。可以一次粘贴多个。") : L.Text("和 .mcp.json 的格式一样。圆点代表已保存的值，不改就保持原样。")), bad, several, noForm);
    }

    /// <summary>Name and value for each of the environment (stdio) or the headers (http, sse).</summary>
    private void Pairs()
    {
        var all = editing.Vars;
        var added = pairs >= 0 && all.Count > pairs;
        pairs = all.Count;
        vars.Children.Clear();
        var command = editing.Draft["transport"].Str == "stdio";
        TextField? last = null;
        for (var i = 0; i < all.Count; i++)
        {
            var (at, dots) = (i, editing.Dots(i));
            last = new TextField($"{(command ? L.Text("环境变量") : L.Text("请求头"))} {i + 1}", all[i].Name, now => editing.NameVar(at, now), command ? "GITHUB_TOKEN" : "Authorization", mono: true) { Width = 200 };
            vars.Children.Add(Parts.Row(6, 1, last, new SecretField($"{L.Text("值")} {i + 1}", all[i].Written, now => editing.WriteVar(at, now, dots), dots is null ? L.Text("值") : L.Text("已保存，留空不改")),
                Parts.Symbol(Icon.Close, L.Text("移除这个变量和它的值"), () => editing.RemoveVar(at), size: 11)));
        }
        var more = Parts.Link(L.Text("加一个"), editing.AddVar);
        more.Margin = new(-4, 0, 0, 0);
        vars.Children.Add(more);
        if (added) last?.Loaded += (sender, _) => ((TextField)sender).TakeFocus();
    }
}
