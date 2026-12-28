using Janus.Base;
using Janus.Design;
using Janus.State;
using Janus.Wire;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;

namespace Janus.Steward;

/// <summary>Connecting an account, step by step as its kind lists them. Every line, choice, check and count is the server's; a key is typed into the system's own field for one.</summary>
public sealed partial class ConnectForm : SheetFrame
{
    private static readonly Uri AppPasswords = new("https://myaccount.google.com/apppasswords");

    private readonly StewardStore store;
    private readonly StewardConnect connect;
    private readonly KeyedPanel parts = new() { Spacing = 14 };
    private readonly Button back;
    /// <summary>What sends the token or opens the browser, while it is there.</summary>
    private Button? verify, login;

    public ConnectForm(StewardStore store, StewardConnect connect)
        : base(store.Root, connect.Flow?.Title ?? connect.Preset.Title, L.Text("下一步"), connect.Next, connect.Preset.Lead, StewardSources.Mark(SourceKind.Connector, connect.Preset.Id, 24), width: 600)
    {
        (this.store, this.connect, Meanwhile, Leaves) = (store, connect, L.Text("正在连…"), true);
        back = Parts.Plain(L.Text("上一步"), connect.Back);
        Also(back);
        Form = parts;
        Watch(connect, Draw);
    }

    private void Draw()
    {
        (verify, login) = connect.At is ConnectStep.Login or ConnectStep.Check ? (verify, login) : (null, null);
        parts.Show([new("steps", connect.Step, Steps), .. Step(), .. Problem()]);
        back.Visibility = connect.Step > 0 ? Visibility.Visible : Visibility.Collapsed;
        back.IsEnabled = !connect.Busy;
        login?.IsEnabled = !connect.Busy;
        verify?.IsEnabled = !connect.Busy && connect.Token.Length > 0;
        Primary = !connect.Last ? L.Text("下一步") : connect.Flow?.Source is not null ? L.Text("保存") : connect.Custom ? L.Text("添加") : L.Text("开始收");
        Blocked = connect.Busy ? L.Text("正在连…") : connect.Ready ? null : connect.At switch
        {
            ConnectStep.Login or ConnectStep.Check => L.Text("先登录"),
            ConnectStep.Preview => L.Text("要先看到会收进什么"),
            _ => L.Text("先填好这一步"),
        };
    }

    /// <summary>Where the sheet is: its steps, the current one marked.</summary>
    private Flow Steps()
    {
        var steps = new Flow { Across = 6 };
        foreach (var (i, (_, label)) in connect.Preset.Steps.Index())
        {
            if (i > 0) steps.Children.Add(Parts.Symbol(Icon.ChevronRight, 9, Theme.Faint));
            steps.Children.Add(Parts.Text($"{i + 1} {label}", Face.Note, i == connect.Step ? Theme.Ink : Theme.Faint));
        }
        return Parts.Named(steps, L.Text($"第 {connect.Step + 1} 步，共 {connect.Preset.Steps.Count} 步：{connect.Preset.Steps[connect.Step].Label}"));
    }

    private IEnumerable<Keyed> Problem()
    {
        if (connect.Flow?.Problem is { } problem) yield return new("problem", problem, () => ProblemView.Note(problem, store.Root));
    }

    private IEnumerable<Keyed> Step() => connect.At switch
    {
        ConnectStep.About => About(),
        ConnectStep.Password => Password(),
        ConnectStep.Login or ConnectStep.Check => SignIn(),
        ConnectStep.Want => [Called(), Want(), .. Tools()],
        ConnectStep.Preview => Preview(),
        ConnectStep.Address => Address(),
        ConnectStep.Tools => Tools(),
        _ => Use(),
    };

    private static TextBlock Said(string text) => Parts.Text(text, wrap: true);
    private static TextBlock Quiet(string text) => Parts.Text(text, Face.Note, Theme.Faint, wrap: true);

    /// <summary>What it reads, where through, what goes to the model and what it never does.</summary>
    private IEnumerable<Keyed> About()
    {
        yield return new("say", null, () => Parts.Facts([.. connect.Preset.Say.Select(s => (s.What, (UIElement?)Said(s.Said)))]));
        yield return new("agree", null, () => Quiet(L.Text("点「下一步」就是同意按上面的方式读，随时可以关掉或移除。")));
    }

    /// <summary>Gmail's address and an app password, made on Google's page for it; the main button checks them.</summary>
    private IEnumerable<Keyed> Password()
    {
        yield return new("how", null, () =>
        {
            var open = Parts.Plain(L.Text("在浏览器里打开 Google 的应用专用密码页"), () => store.Root.Services.Effects.Open(AppPasswords));
            open.HorizontalAlignment = HorizontalAlignment.Left;
            return Parts.Column(10, Said(L.Text("Gmail 用「应用专用密码」登录：在 Google 账号里生成一个 16 位的密码，和邮箱一起填到这里。")), open,
                Quiet(L.Text("名字随便起，比如 Janus。打不开这一页，是因为还没开两步验证：先在 Google 账号的「安全性」里打开。")));
        });
        yield return new("fields", connect.Signed, () => Parts.Column(14,
            Parts.FormField(L.Text("邮箱"), new TextField(L.Text("邮箱"), connect.Address, t => connect.Address = t, "you@gmail.com") { Takes = !connect.Signed }),
            Parts.FormField(L.Text("应用专用密码"), new SecretField(L.Text("应用专用密码"), connect.Password, t => connect.Password = t, "xxxx xxxx xxxx xxxx") { Takes = !connect.Signed },
                L.Text("这个密码能登录你的邮箱，只存在这台电脑上，不进数据库和日志。Janus 只用它读，不发信、不改动，随时可以在 Google 那边删掉。"))));
        foreach (var line in Signed()) yield return line;
    }

    /// <summary>Signing in in the browser, or what looking at a server of the person's own found, with a token to give when it asks for one.</summary>
    private IEnumerable<Keyed> SignIn()
    {
        if (connect.Flow is not { } flow) yield break;
        if (flow.Checks.Count > 0) yield return new("checks", flow.Checks, () => Parts.Column(4, [.. flow.Checks.Select(c => Marked(c.Ok ? Icon.Check : Icon.Warning, c.Line, c.Ok ? Theme.Ink : Theme.You))]));
        if (flow.PassesThrough is { } through) yield return new("through", through, () => Parts.Inset(Said(through)));
        if (!flow.Signed && flow.Login == ConnectLogin.Oauth)
        {
            if (flow.Waits) yield return new("waits", null, () => Waiting(L.Text("等你在浏览器里完成…")));
            yield return new("login", flow.LoginLine, () =>
            {
                login = Parts.Plain(flow.LoginLine, () => _ = Do(connect.Login));
                login.HorizontalAlignment = HorizontalAlignment.Left;
                return login;
            });
        }
        if (!flow.Signed && flow.Login == ConnectLogin.Token)
            yield return new("token", null, () =>
            {
                verify = Parts.Plain(L.Text("验证"), () => _ = Do(connect.Verify));
                var header = new TextField("header", connect.Header, t => connect.Header = t, "Authorization") { Width = 170 };
                return Parts.Column(10, Said(L.Text("没有 OAuth 的服务器在这里填令牌：header 名（默认 Authorization）和值，值只存在这台电脑上。")),
                    Parts.Row(8, 1, header, new SecretField(L.Text("值"), connect.Token, t => connect.Token = t, L.Text("值")), verify));
            });
        foreach (var line in Signed()) yield return line;
    }

    private IEnumerable<Keyed> Signed()
    {
        if (connect.Flow?.SignedLine is { } line) yield return new("signed", line, () => Marked(Icon.Check, line, Theme.Add));
    }

    private static Grid Marked(Icon icon, string line, Microsoft.UI.Xaml.Media.Brush color) => Parts.Row(8, 1, Parts.Symbol(icon, 13, color), Parts.Text(line, color: color, wrap: true));

    private static StackPanel Waiting(string words) => Parts.Line(8, new ProgressRing { Width = 14, Height = 14, MinWidth = 0, MinHeight = 0 }, Parts.Text(words, color: Theme.Dim));

    private Keyed Called() => new("name", null, () => Parts.FormField(L.Text("名字"), new TextField(L.Text("名字"), connect.Name, t => connect.Name = t)));

    private Keyed Want() => new("want", connect.Flow?.Want, () => WantEditor.WantField(connect.Flow?.Want ?? new("", "", ""), connect.Want, t => connect.Want = t).Whole);

    /// <summary>What it may be looked into with while answering: the read-only tools to turn on, the others named and locked.</summary>
    private IEnumerable<Keyed> Tools()
    {
        if (connect.Flow is not { Tools.Count: > 0 } flow) yield break;
        yield return new("tools", (flow.Tools, flow.LockedLine), () => Parts.Column(8,
            [Parts.Text(L.Text("回答时能查"), Face.Strong), .. flow.Tools.Select(Tool), flow.LockedLine is { } locked ? Quiet(locked) : null]));
    }

    private Grid Tool(StewardConnection.Tool tool)
    {
        var box = StewardParts.Box(tool.Name, connect.Tools.Contains(tool.Name), on => connect.Use(tool.Name, on));
        box.IsEnabled = tool.ReadOnly;
        var about = Quiet(tool.Description);
        (about.MaxLines, about.TextTrimming) = (2, TextTrimming.CharacterEllipsis);
        var row = Parts.Row(10, 1, box, Parts.Column(1, Parts.Line(8, Parts.Text(tool.Name, Face.MonoText), Parts.Tag(tool.ReadOnly ? L.Text("只读") : L.Text("会改东西"))), about));
        if (!tool.ReadOnly) row.Opacity = 0.55;
        return row;
    }

    /// <summary>What collecting would bring in, as set: a few it would keep and skip, and what happens next.</summary>
    private IEnumerable<Keyed> Preview()
    {
        yield return new("preview", (connect.Preview, connect.Busy), () => connect switch
        {
            { Preview: { } p } => Parts.Column(12, Parts.Text(p.Line, Face.Strong, wrap: true), Few(L.Text("会收进的，举几条"), p.Kept), Few(L.Text("会跳过的，举几条"), p.Skipped), Quiet(p.Note)),
            { Busy: true } => Waiting(L.Text("正在看最近 7 天…")),
            // It did not go through; the sheet says why.
            _ => StewardParts.Link(L.Text("再试一次"), L.Text("再试一次"), connect.Look),
        });
    }

    private static StackPanel? Few(string title, Many<(string Title, string Detail)> of) =>
        of.Count == 0 ? null : Parts.Column(6, [Parts.Text(title, color: Theme.Dim), .. of.Select(o => Lines.Two(o.Title, o.Detail))]);

    /// <summary>A server of the person's own: its address, or a config pasted from another app.</summary>
    private IEnumerable<Keyed> Address()
    {
        yield return new("ways", null, () => new Segmented<bool>(L.Text("怎么加"), [(false, L.Text("填地址")), (true, L.Text("粘贴配置"))], connect.Pasting, to => connect.Pasting = to));
        if (connect.Pasting)
            yield return new("config", null, () => Parts.FormField(L.Text("Claude 的 .mcp.json、VS Code 的 servers，或单个服务器"),
                new TextField(L.Text("粘贴配置"), connect.Config, t => connect.Config = t, """{ "mcpServers": { "kb": { "type": "http", "url": "https://…" } } }""", lines: 140, mono: true),
                L.Text("只认 http 和 sse；在这台电脑上用命令启动的服务器暂时不支持。")));
        else
            yield return new("address", null, () => Parts.FormField(L.Text("服务器地址"), new TextField(L.Text("服务器地址"), connect.Url, t => connect.Url = t, "https://example.com/mcp"),
                L.Text("要 https 地址，只有这台电脑的地址可以用 http。")));
    }

    /// <summary>Its name, and whether it is only looked into while answering or collected from too, as the person wants.</summary>
    private IEnumerable<Keyed> Use()
    {
        yield return Called();
        yield return new("collects", connect.Collects, () => Parts.Setting(L.Text("也收"), connect.Collects ? L.Text("收集的 Agent 定时用这些工具看一遍，收你想要的") : L.Text("现在只查不收：回答你时用勾上的工具查"),
            new Switch(L.Text("也收"), connect.Collects, on => connect.Collects = on)));
        if (connect.Collects) yield return Want();
    }
}
