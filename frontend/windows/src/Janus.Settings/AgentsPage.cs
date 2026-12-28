using Janus.Base;
using Janus.Design;
using Janus.People;
using Janus.State;
using Janus.Wire;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;

namespace Janus.Settings;

/// <summary>Settings › Agent: the programs that do the work, a row each. A row says whether it can work now and opens on the rest: its sign-in and check, its runtime, who uses it, its quota and
/// what is done to it. The ones that need the person are open to begin with. Below, one more of any kind, and what of the person's folder agents do not see.</summary>
public sealed partial class AgentsPage : View
{
    private readonly AppStores stores;
    private readonly AppStore root;
    private readonly AgentsStore agents;
    private readonly KeyedPanel rows = new();
    private readonly StackPanel more = new() { Spacing = 10 };
    private readonly Button ask;
    private readonly HostEnvPart hostEnv;
    /// <summary>Rows opened or closed by hand; the rest are open while their Agent cannot work.</summary>
    private readonly Dictionary<string, bool> open = [];

    public AgentsPage(AppStores stores)
    {
        (this.stores, root, agents) = (stores, stores.Root, stores.Agents);
        hostEnv = new(stores);
        ask = Parts.Plain(L.Text("让 Agent 来配置"), () => { });
        Popover.Under(ask, 420, SetupLine);
        ToolTipService.SetToolTip(ask, L.Text("复制一段话给你终端里的 Claude Code 或 Codex，由它来配置 Janus"));
        Content = Parts.Page(L.Text("Agent"), Parts.Column(0,
            Parts.Intro(L.Text("干活的程序。每个都在自己的隔离目录里运行，不影响你本机的配置。")), rows,
            Parts.Block(L.Text("再加一个"), more, note: L.Text("同一种可以加多个，各用各的账号或密钥。带过来时只复制，不改动你本机的配置。")), hostEnv), ask);
        Watch(root, Draw, nameof(AppStore.Setup));
        Watch(root, Kinds, nameof(AppStore.Meta));
        Watch(agents, Draw, nameof(AgentsStore.Runtimes));
        Watch(root, Section, nameof(AppStore.SettingsSection));
        Loaded += (_, _) => _ = agents.LoadRuntimes();
        Unloaded += (_, _) => agents.Leave();
    }

    private async void Section()
    {
        if (root.SettingsSection != SettingsSection.HostEnv || !IsLoaded) return;
        root.TakeSection();
        // It is the page's last part: only with its list is there enough under its title to stand at the top.
        await stores.HostEnv.Load();
        UpdateLayout();
        hostEnv.StartBringIntoView(new() { VerticalAlignmentRatio = 0, AnimationDesired = false });
    }

    private void Kinds()
    {
        var kinds = new Flow();
        more.Children.Clear();
        more.Children.Add(kinds);
        foreach (var k in root.Meta["kinds"].Array)
        {
            // One this computer cannot have is not offered; why, the server says.
            if (k["unavailable"].String is { } why)
            {
                more.Children.Add(Parts.Text(why, Face.Note, Theme.Dim, wrap: true));
                continue;
            }
            var (id, name) = (k["id"].Str, L.CatalogText(k["name"].Str));
            var add = Parts.Plain(name, () => root.Show(new AgentSheet(null, id)));
            add.Content = Parts.Line(7, new AgentLogo(id, 15), Parts.Text(name));
            Parts.Named(add, L.Text($"添加 {name}"));
            ToolTipService.SetToolTip(add, L.Text($"复制这台电脑上 {name} 的配置，或填一个密钥"));
            kinds.Children.Add(add);
        }
    }

    private void Draw()
    {
        var setup = root.Setup;
        ask.IsEnabled = setup?.SetupLine.Length > 0;
        var all = setup?.Agents ?? [];
        List<Keyed> shown = [];
        if (setup is not null && all.Count == 0) shown.Add(new("none", null, () => Parts.Empty(L.Text("还没有接入 Agent。从下面挑一个，把你在这台电脑上用的配置和凭据带过来。"))));
        foreach (var a in all) shown.AddRange(Row(a));
        rows.Show(shown);
    }

    // MARK: A row

    private IEnumerable<Keyed> Row(Json a)
    {
        var (id, name) = (a["id"].Str, a["name"].Str);
        var isOpen = open.GetValueOrDefault(id, !a["unavailable"].IsNull);
        yield return new($"{id} head", (name, a["summary"], a["pill"], a["kind"], isOpen), () => Head(a, isOpen));
        if (!isOpen) yield break;
        var runtime = agents.Runtime(a["kind"].Str);
        yield return new($"{id} phase", (a["phase"], a["phaseNote"], a["loginNote"], a["loginLink"], a["checks"], a["problem"]), () => Under(Phase(a), 14));
        var users = string.Join(L.Text("、"), root.Staff.Where(e => e.Json["agent"].Str == id).Select(e => e.Name));
        var standIn = root.Agent(a["standIn"].Str)?["name"].Str;
        var leads = root.CanLead(new(One.Kind.Agent, id));
        yield return new($"{id} facts", (runtime, a["computerUse"], a["quota"], a["outOfQuotaAt"], users, standIn, leads), () => Under(Facts(a, runtime, users, standIn, leads), 14));
        yield return new($"{id} actions", (a["loginLine"], a["checkedAt"].IsNull, a.Phase() == AgentPhase.Checking, runtime?["line"]["menu"], runtime?["line"]["running"]), () =>
            new Border { Child = Under(Actions(a, runtime), 18), BorderBrush = Theme.Line, BorderThickness = new(0, 0, 0, 1) });
    }

    /// <summary>What a row opens on stands under its name.</summary>
    private static Border Under(UIElement? part, double below) => new() { Child = part, Padding = part is null ? new(0) : new(42, 0, 0, below) };

    private Border Head(Json a, bool isOpen)
    {
        var (id, name, tone) = (a["id"].Str, a["name"].Str, a["pill"]["tone"].Named(Tone.Gray));
        var waits = tone is Tone.Amber or Tone.Red;
        var pill = Parts.Text(a["pill"]["text"].Str, waits ? Face.FineStrong : Face.Note, waits ? Theme.You : Theme.Dim);
        var line = Parts.Row(14, 1, new Avatar(root, root.Person(new(One.Kind.Agent, id)), 28), Parts.Column(1, Parts.Text(name), Parts.Text(a["summary"].Str, Face.Note, Theme.Faint)), pill,
            Parts.Symbol(isOpen ? Icon.ChevronUp : Icon.ChevronDown, 10, Theme.Faint));
        line.Padding = new(8, 12, 8, 12);
        var button = Parts.Bare(line, name, () =>
        {
            open[id] = !isOpen;
            Draw();
        });
        (button.HorizontalAlignment, button.Margin) = (HorizontalAlignment.Stretch, new(-8, 0, -8, 0));
        Microsoft.UI.Xaml.Automation.AutomationProperties.SetItemStatus(button, $"{a["pill"]["text"].Str} {(isOpen ? L.Text("已展开") : L.Text("已收起"))}");
        return new() { Child = button, BorderBrush = Theme.Line, BorderThickness = new(0, 0, 0, isOpen ? 0 : 1) };
    }

    /// <summary>What its phase needs, in the server's words (`phaseNote`): the sign-in under way, signing in or how the last one ended, the check's steps, what its failure means.</summary>
    private StackPanel? Phase(Json a)
    {
        var (id, note) = (a["id"].Str, a["phaseNote"].Str);
        UIElement? now = a.Phase() switch
        {
            AgentPhase.LoggingIn => Parts.Column(8, Parts.Text(note, wrap: true), Parts.Line(10, Parts.Plain(L.Text("取消登录"), () => _ = agents.CancelLogin(id)),
                a.LoginPage() is { } page ? Parts.Link(L.Text("浏览器没有打开？点这里"), () => root.Services.Effects.Open(page)) : null)),
            AgentPhase.LoggedOut => SettingsParts.Note(note, Parts.Primary(L.Text("登录"), () => _ = agents.Login(id))),
            AgentPhase.Checking => SettingsParts.Checks(a),
            AgentPhase.Error when Problem.Of(a["problem"]) is { } problem => ProblemView.Note(problem, root, here: "agents"),
            AgentPhase.Unchecked => Parts.Text(note, color: Theme.Dim, wrap: true),
            _ => null,
        };
        var ended = a["loginNote"].String is { } said ? SettingsParts.Note(said) : null;
        return now is null && ended is null ? null : Parts.Column(10, now, ended);
    }

    private Grid Facts(Json a, Json? runtime, string users, string? standIn, bool leads)
    {
        var id = a["id"].Str;
        var hire = Parts.Link(L.Text("新建一位"), () => root.NewEmployee(id));
        ToolTipService.SetToolTip(hire, L.Text("在这个 Agent 上新建数字员工"));
        return Parts.Facts(
            (L.Text("能当负责人"), Parts.Text(leads ? L.Text("能") : L.Text("不能，可以做协作者、对话和值班"), wrap: true)),
            (L.Text("运行组件"), runtime is null ? null : new RuntimeFact(root, agents, runtime)),
            (L.Text("操作电脑"), a["computerUse"].Truthy ? ComputerUse(a["computerUse"]) : null),
            (L.Text("谁在用"), Parts.Line(10, Parts.Text(users.Length == 0 ? L.Text("还没有数字员工用它") : users, wrap: true), hire)),
            (L.Text("额度"), a.HasQuota() ? Quota(a) : null),
            (L.Text("额度用完时"), Parts.Line(6, Parts.Text(standIn is null ? L.Text("先问我") : L.Text($"换成 {standIn}")), Parts.Link(L.Text("更改"), () => Edit(id)))));
    }

    /// <summary>Whether its sessions can operate this computer, in the service's words: what to know or do about it, why it does not work, and getting it again where that helps.</summary>
    private StackPanel ComputerUse(Json line)
    {
        var problem = Problem.Of(line["problem"]);
        return Parts.Column(3, Parts.Line(8, Parts.Text(line["text"].Str, color: problem is null ? null : Theme.You),
            problem is null ? null : Popover.Under(Parts.Link(L.Text("查看原因"), () => { }), 420, close => Reason(problem, "computer-use", L.Text("操作电脑的程序日志"), close)),
            line["retry"].Truthy ? Parts.Link(L.Text("重试"), () => _ = agents.PrepareComputerUse()) : null), Parts.Text(line["note"].Str, Face.Note, Theme.Dim, wrap: true));
    }

    private StackPanel Reason(Problem problem, string log, string title, Action close) =>
        Parts.Column(10, new ProblemView(problem, root) { Margin = new(6) }, Parts.Link(L.Text("查看日志"), () =>
        {
            close();
            root.Show(new LogSheet(log, title));
        }));

    /// <summary>How its account stands: that it ran out the last time it was used, until the person says it is back or the next reply does, and each window its runtime last reported.</summary>
    private StackPanel Quota(Json a)
    {
        var windows = new Grid { ColumnSpacing = 16, RowSpacing = 4 };
        for (var i = 0; i < 3; i++) windows.ColumnDefinitions.Add(new() { Width = i == 2 ? new(1, GridUnitType.Star) : GridLength.Auto });
        foreach (var w in a["quota"]["windows"].Array)
        {
            var row = windows.RowDefinitions.Count;
            windows.RowDefinitions.Add(new() { Height = GridLength.Auto });
            var said = new[] { Parts.Text(w["name"].Str), Parts.Text(w["used"].Str, color: w["tone"].Named(Tone.Gray) == Tone.Amber ? Theme.You : null), Parts.Text(w["resets"].Str, color: Theme.Dim) };
            for (var i = 0; i < 3; i++)
            {
                Grid.SetRow(said[i], row);
                Grid.SetColumn(said[i], i);
                windows.Children.Add(said[i]);
            }
        }
        return Parts.Column(5,
            a["outOfQuotaAt"].Double is { } at ? Parts.Line(6, Parts.Text(L.Text($"上次用到时用完了（{Format.Ago(at, Format.NowMs())}）"), color: Theme.You), Parts.Link(L.Text("已经恢复"), () => _ = agents.QuotaBack(a["id"].Str))) : null,
            windows.Children.Count == 0 ? null : windows, a["quota"].Truthy ? Parts.Text(a["quota"]["note"].Str, Face.Note, Theme.Dim, wrap: true) : null);
    }

    private Flow Actions(Json a, Json? runtime)
    {
        var (id, all) = (a["id"].Str, new Flow());
        if (a["loginLine"]["menu"].String is { } login) all.Children.Add(Parts.Plain(login, () => _ = agents.Login(id)));
        var check = Parts.Plain(a["checkedAt"].IsNull ? L.Text("检查") : L.Text("重新检查"), () => _ = agents.Check(id));
        check.IsEnabled = a.Phase() != AgentPhase.Checking;
        ToolTipService.SetToolTip(check, L.Text("依次检查运行组件、凭据、启动、会话，再让它真回一句话"));
        all.Children.Add(check);
        all.Children.Add(Parts.Plain(L.Text("编辑"), () => Edit(id)));
        if (runtime is not null && Versions(runtime) is { } versions) all.Children.Add(versions);
        all.Children.Add(Parts.Danger(L.Text("删除…"), () => _ = agents.Delete(id)));
        return all;
    }

    /// <summary>The runtime's versions installed before, to go back to, and the current one, to install again.</summary>
    private DropDownButton? Versions(Json runtime)
    {
        var items = runtime["line"]["menu"].Array;
        if (items.Count == 0) return null;
        List<MenuFlyoutItemBase> menu = [];
        for (var i = 0; i < items.Count; i++)
        {
            var item = items[i];
            if (i > 0 && items[i - 1]["action"] != item["action"]) menu.Add(new MenuFlyoutSeparator());
            var entry = new MenuFlyoutItem { Text = item["label"].Str };
            entry.Click += (_, _) => _ = agents.Choose(runtime["id"].Str, item);
            menu.Add(entry);
        }
        var button = Parts.Choice(L.Text("版本"), L.Text("版本"), menu, Face.Text);
        (button.IsEnabled, button.Background) = (!runtime["line"]["running"].Truthy, Theme.Up);
        ToolTipService.SetToolTip(button, L.Text("切到装过的版本，或者重新安装现在这个。同一类 Agent 共用这个组件，换过以后从下个会话开始用。"));
        return button;
    }

    private void Edit(string id) => root.Show(new AgentSheet(id));

    /// <summary>「让 Agent 来配置」: the line the person pastes into their own Claude Code or Codex, which then sets Janus up with the `janus` command. The line is the server's.</summary>
    private StackPanel SetupLine(Action close)
    {
        var line = Parts.Text(root.Setup?.SetupLine ?? "", Face.MonoText, wrap: true);
        line.IsTextSelectionEnabled = true;
        var copy = Parts.Primary(L.Text("复制"), () =>
        {
            root.Services.Effects.Copy(root.Setup?.SetupLine ?? "");
            root.Show(L.Text("已复制，粘贴给你的 Agent"));
            close();
        });
        copy.HorizontalAlignment = HorizontalAlignment.Right;
        var all = Parts.Column(10, Parts.Text(L.Text("让你的 Agent 来配置"), Face.Strong),
            Parts.Text(L.Text("把这段话发给你终端里的 Claude Code 或 Codex。它先看这台电脑和 Janus 的现状、给出方案，你确认后再动手。"), Face.Note, wrap: true), Parts.Inset(line),
            Parts.Text(L.Text("它能配 Agent 的凭据和登录、数字员工用哪个 Agent、管家的模型。项目、团队预设、管家的隐私同意和删除仍在应用里做。配置时保持 Janus 开着。"), Face.Note, Theme.Dim, wrap: true), copy);
        all.Padding = new(8);
        return all;
    }
}
