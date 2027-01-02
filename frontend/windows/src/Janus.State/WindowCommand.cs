using Janus.Base;
using Janus.Wire;

namespace Janus.State;

/// <summary>
/// Something the window does from its menu and, where it has <paramref name="Keys"/>, from the keyboard. Both are made of <see cref="All"/>, and so is the list of keys in the settings (<see cref="KeyList"/>): a new command is one line there.
/// </summary>
/// <param name="Place">The part of the menu it is in.</param>
/// <param name="Label">What the menu says; null leaves it out for now.</param>
/// <param name="Keys">As the menu writes them: `Ctrl+Shift+M`.</param>
/// <param name="On">Whether it applies now. One that does not stays in the menu, disabled.</param>
/// <param name="Taken">Who takes the keys.</param>
public sealed record WindowCommand(WindowCommand.Places Place, Func<AppStores?, string?> Label, string Keys, Func<AppStores, bool> On, Action<AppStores> Run, WindowCommand.By Taken = WindowCommand.By.Window)
{
    public enum Places { New, Show, Task, Help, Settings }

    public enum By
    {
        /// <summary>The window, wherever the keyboard is.</summary>
        Window,
        /// <summary>The window, unless the keyboard is in a field, for which they do the same to what is written there.</summary>
        WindowUnlessTyping,
        /// <summary>The field of the page, while nothing is written in it.</summary>
        Field,
    }

    /// <summary>What the list of keys calls it, where the menu's words go by what is open. Two with the same words share a line there.</summary>
    public Func<string>? Listed { get; init; }

    /// <summary>When its keys work, where the words alone would not say.</summary>
    public Func<string>? When { get; init; }

    private static string Empty() => L.Text("有审批或提问，并且输入框空着时");
    private static string Elsewhere() => L.Text("键盘不在输入框里时");

    /// <summary>In the order of the menu.</summary>
    public static readonly IReadOnlyList<WindowCommand> All =
    [
        new(Places.New, _ => L.Text("新建"), "Ctrl+N", Always, s => s.Root.Open(new Screen.Start(StartPlace.Anywhere))),
        new(Places.New, _ => L.Text("新建临时对话"), "Ctrl+Shift+T", Always, s => s.Root.Open(new Screen.Start(StartPlace.InNone))),
        new(Places.New, _ => L.Text("新建项目…"), "Ctrl+Shift+N", Always, s => s.Root.Show(new NewProjectSheet())),
        new(Places.New, _ => L.Text("打开 Markdown 文件…"), "Ctrl+O", Always, s => _ = s.Root.PickDocuments()),

        new(Places.Show, _ => L.Text("改动"), "Ctrl+1", s => Paged(s) is not null, s => Paged(s)?.Panel.Toggle(new PanelTab.Changes())),
        new(Places.Show, _ => L.Text("验收标准"), "Ctrl+2", s => Paged(s) is { Owner: Owner.Run }, s => Paged(s)?.Panel.Toggle(new PanelTab.Plan())),
        new(Places.Show, _ => L.Text("产出"), "Ctrl+3", s => Paged(s) is not null, s => Paged(s)?.Panel.Toggle(new PanelTab.Files())),
        new(Places.Show, _ => L.Text("审计日志"), "Ctrl+4", s => Paged(s) is { Owner: Owner.Run }, s => Paged(s)?.Panel.Toggle(new PanelTab.Audit())),
        new(Places.Show, s => s is not null && Full(s) == true ? L.Text("右侧面板和对话并排") : L.Text("右侧面板铺满页面"), "Ctrl+Shift+M", s => Full(s) is not null, Fill),
        new(Places.Show, s => s?.Sidebar.Open == false ? L.Text("显示侧栏") : L.Text("隐藏侧栏"), "Ctrl+B", Always, s => s.Sidebar.Open = !s.Sidebar.Open) { Listed = () => L.Text("显示或隐藏侧栏") },
        new(Places.Show, s => s?.Root.Undoing.Last is { } last ? L.Text($"撤销{last.Name}") : null, "Ctrl+Z", s => s.Root.Undoing.Last is not null, s => s.Root.Undoing.Undo(), By.WindowUnlessTyping) { Listed = () => L.Text("撤销、重做"), When = Elsewhere },
        new(Places.Show, s => s?.Root.Undoing.Next is { } next ? L.Text($"重做{next.Name}") : null, "Ctrl+Y", s => s.Root.Undoing.Next is not null, s => s.Root.Undoing.Redo(), By.WindowUnlessTyping) { Listed = () => L.Text("撤销、重做"), When = Elsewhere },
        new(Places.Show, _ => L.Text("返回"), "Alt+←", s => s.Root.CanGoBack, s => s.Root.GoBack()) { Listed = () => L.Text("返回、前进") },
        new(Places.Show, _ => L.Text("前进"), "Alt+→", s => s.Root.CanGoForward, s => s.Root.GoForward()) { Listed = () => L.Text("返回、前进") },
        new(Places.Show, _ => L.Text("刷新"), "F5", Always, s => _ = s.Root.ReadAll()),

        new(Places.Task, s => s is not null && Task(s)?.View.Team.Paused == true ? L.Text("继续") : L.Text("暂停"), "Ctrl+Shift+P", s => Task(s)?.MayTurn == true, s => _ = Task(s)?.TurnPause()) { Listed = () => L.Text("暂停或继续任务") },
        new(Places.Task, _ => L.Text("从中断处继续"), "", s => Task(s)?.View.May("resumeRun").Ok == true, s => _ = Task(s)?.Do(Task(s)!.Lead, Mode.Act.ResumeRun)),
        new(Places.Task, _ => L.Text("停止任务…"), "", s => Task(s)?.View.May("cancel").Ok == true, s => _ = Task(s)?.Stop()),
        // The server's words: only a turn that can be stopped has them.
        new(Places.Task, s => s is null ? null : Turn(s)?.Label, "", s => Turn(s) is not null, s => _ = Open(s)?.Do(Open(s)!.Lead, Mode.Act.Interrupt)),
        new(Places.Task, _ => L.Text("选建议的回答"), "Ctrl+Enter", s => Open(s) is { } run && run.MayAnswer(run.Lead, deny: false), s => Open(s)?.AnswerDocked(Open(s)!.Lead, deny: false), By.Field) { When = Empty },
        new(Places.Task, _ => L.Text("拒绝这一次"), "Ctrl+Backspace", s => Open(s) is { } run && run.MayAnswer(run.Lead, deny: true), s => Open(s)?.AnswerDocked(Open(s)!.Lead, deny: true), By.Field) { When = Empty },
        new(Places.Task, s => s is not null && Open(s)?.View.Chat == true ? L.Text("删除对话…") : L.Text("删除任务…"), "",
            s => Open(s) is { } run && (run.Owner == Owner.Run || run.View.Chat) && run.View.May("delete").Ok, s => _ = Open(s)?.Delete()),
        new(Places.Task, _ => L.Text("复制交付摘要"), "Ctrl+Shift+C", s => Open(s)?.View.Summary is not null, s => Open(s)?.CopySummary()),
        new(Places.Task, _ => L.Text("回到实时"), "", s => Task(s)?.Replay is not null, s => Task(s)?.GoTo(null)),
        new(Places.Task, _ => L.Text("导出审计日志…"), "Ctrl+Shift+E", s => Open(s) is not null, s => _ = Open(s)?.Export()),

        new(Places.Help, _ => L.Text("新手引导"), "", Always, s => s.Root.ReplayGuide()),
        new(Places.Help, _ => L.Text("开始使用清单"), "", Always, s => _ = s.Root.ShowGetStarted()),
        new(Places.Help, _ => L.Text("反馈问题…"), "", Always, s => s.Root.OpenSettings(SettingsSection.Feedback)),
        new(Places.Settings, _ => L.Text("检查更新…"), "", Always, s => _ = s.Root.CheckForUpdates()),
        new(Places.Settings, _ => L.Text("设置…"), "Ctrl+,", Always, s => s.Root.OpenSettings()) { Listed = () => L.Text("打开设置") },
    ];

    private static bool Always(AppStores s) => true;

    /// <summary>What the window shows, once read.</summary>
    private static RecordModel? Open(AppStores s) => !s.Root.ShowingSettings && s.Records.Shown is { Loaded: true } run ? run : null;

    /// <summary>The same where it is a team's task.</summary>
    private static RecordModel? Task(AppStores s) => Open(s) is { Owner: Owner.Run } run ? run : null;

    /// <summary>The same where its page has the panel: a consolidation's has none, nor has a task's that waits for its turn.</summary>
    private static RecordModel? Paged(AppStores s) => Open(s) is { } run && run.View.Consolidation is null && !(run.Owner == Owner.Run && run.Replay is null && run.View.Team.Waits) ? run : null;

    private static Mode.Button? Turn(AppStores s) => Open(s) is { Live: true } run ? run.Lead.Session.Mode.Buttons.FirstOrDefault(b => b.Act == Mode.Act.Interrupt) : null;

    /// <summary>Whether the panel of the page has all of it; null while there is none open.</summary>
    private static bool? Full(AppStores s) =>
        OnSteward(s) ? s.Steward.Tab is null ? null : s.Steward.Full : Paged(s) is { Panel: { Open: not null } panel } ? panel.Full : null;

    private static void Fill(AppStores s)
    {
        if (Full(s) is not { } full) return;
        if (OnSteward(s)) s.Steward.Full = !full;
        else Paged(s)!.Panel.Full = !full;
    }

    private static bool OnSteward(AppStores s) => !s.Root.ShowingSettings && s.Root.Screen is Screen.Steward;
}
