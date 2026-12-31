using Janus.Base;
using Janus.Design;
using Janus.People;
using Janus.State;
using Microsoft.UI.Dispatching;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;

namespace Janus.Employees;

/// <summary>The digital employees a chat proposed, for the person to save: each one with its duty and instructions to read, ticked or not (new ones whose name is taken start unticked), and one Agent
/// for the new ones. A change to a saved one says what it changes and keeps that one's Agent. Nothing is saved until they choose Create (Save); a new one never replaces anyone.</summary>
public sealed partial class ProposalEditor : SheetFrame
{
    public ProposalEditor(AppStore root, ProposalDraft draft)
        : base(root, draft.AnyChange ? L.Text("创建或修改数字员工") : L.Text("创建数字员工"), Act(draft), () => root.CreateProposed(draft),
            draft.AnyChange ? L.Text("对话里提议的新数字员工和对已有的人的修改。看过指令，需要时改一改，勾选要的人；修改不动它原来的 Agent、模型和权限。")
                : L.Text("对话里提议的数字员工。看过指令，需要时改一改，勾选要的人，选好由哪个 Agent 来做。"), width: 700)
    {
        var list = Parts.Column(14);
        foreach (var group in draft.Proposal["groups"].Array)
        {
            var people = Parts.Column(0, Parts.Heading(Parts.Text(group["title"].Str, Face.Strong)));
            foreach (var n in group["employees"].Strings)
            {
                if (draft.Employees.FirstOrDefault(e => ProposalDraft.Number(e) == n) is not { } proposed) continue;
                var row = new ProposedRow(root, draft, proposed);
                people.Children.Add(Parts.Lined(row));
                // Opened from one on the card: at that one. After the sheet put the focus at its start.
                if (n == draft.Focus) row.Loaded += (_, _) => DispatcherQueue.TryEnqueue(DispatcherQueuePriority.Low, () => row.StartBringIntoView(new() { VerticalAlignmentRatio = 0, AnimationDesired = false }));
            }
            list.Children.Add(people);
        }
        Form = list;
        // Only new ones take the Agent: a change keeps its own.
        if (draft.AnyNew)
        {
            var agents = new ChoiceField(L.Text("由谁来做"), [new("", L.Text("稍后再选")), .. root.WorkingAgents.Select(a => new Option(a["id"].Str, a["name"].Str, AgentKind: a["kind"].Str))], draft.Agent, a => draft.Agent = a);
            ToolTipService.SetToolTip(agents, draft.AnyChange ? L.Text("新的人都用这个 Agent 的默认模型和权限，之后可以逐个改") : L.Text("这一批都用这个 Agent 的默认模型和权限，之后可以逐个改"));
            Also(Parts.Line(10, Parts.Text(L.Text("由谁来做"), color: Theme.Dim), agents));
        }
        Watch(draft, () =>
        {
            Primary = Act(draft);
            Blocked = draft.Picks.Count > 0 ? null : draft.AnyChange ? L.Text("先勾选要保存的数字员工") : L.Text("先勾选要创建的数字员工");
        }, nameof(ProposalDraft.Picks));
    }

    private static string Act(ProposalDraft draft) => draft.AnyChange ? L.Text($"保存 {draft.Picks.Count} 位") : L.Text($"创建 {draft.Picks.Count} 位");
}

/// <summary>One of those proposed: ticked or not, what it is, and its instructions to read or all of it to change.</summary>
internal sealed partial class ProposedRow : View
{
    private readonly AppStore root;
    private readonly ProposalDraft draft;
    private readonly Json proposed;
    private readonly string n;
    private readonly CheckBox tick = new() { MinWidth = 0, VerticalAlignment = VerticalAlignment.Top };
    private readonly KeyedPanel head = new();
    private readonly Border body = new();
    private bool open, showing;
    private (bool Editing, bool Open)? laid;

    public ProposedRow(AppStore root, ProposalDraft draft, Json proposed)
    {
        (this.root, this.draft, this.proposed, n) = (root, draft, proposed, ProposalDraft.Number(proposed));
        tick.IsEnabled = !ProposalDraft.Gone(proposed);
        void Ticked(object sender, RoutedEventArgs e) { if (!showing) draft.Pick(n, tick.IsChecked == true); }
        tick.Checked += Ticked;
        tick.Unchecked += Ticked;
        var face = new Avatar(root, Person.Of(proposed) with { Id = "", Picture = false, AgentKind = null }, 26) { VerticalAlignment = VerticalAlignment.Top };
        Content = Parts.Column(6, Parts.Row(10, 2, tick, face, head), body);
        Watch(draft, Draw, nameof(ProposalDraft.Picks), nameof(ProposalDraft.Edits));
    }

    private void Draw()
    {
        var (now, editing, edited) = (draft.Now(proposed), draft.Editing(n), draft.Edited(proposed));
        var name = now["name"].Str;
        Parts.Named(tick, ProposalDraft.Changes(proposed) ? L.Text($"修改 {name}") : L.Text($"创建 {name}"));
        showing = true;
        tick.IsChecked = draft.Picks.Contains(n);
        showing = false;
        // The service marks the proposed name; one the person typed is looked up as they type it.
        var taken = !ProposalDraft.Changes(proposed) && (editing ? root.Named(name) : proposed["existing"].Truthy);
        head.Show([new("head", (name, now["duty"], now["lead"], editing, edited, taken, open), () => Head(now, editing, edited, taken))]);
        if (laid == (editing, open)) return;
        laid = (editing, open);
        body.Child = editing ? Editor(now) : open ? Instructions() : null;
        body.Margin = new(0, body.Child is null ? 0 : 4, 0, 0);
    }

    private Grid Head(Json now, bool editing, bool edited, bool taken)
    {
        var name = now["name"].Str;
        var title = new Flow { Children = { Parts.Text(name, Face.Strong) } };
        if (now["lead"].Truthy) title.Children.Add(Parts.Tag(L.Text("负责人")));
        if (ProposalDraft.Changes(proposed)) title.Children.Add(Parts.Tag(L.Text("修改已有")));
        else if (taken) title.Children.Add(Parts.Tag(L.Text("已有同名"), Tone.Amber));
        if (edited) title.Children.Add(Parts.Tag(L.Text("已修改")));
        var duty = Parts.Text(now["duty"].Str is { Length: > 0 } says ? says : L.Text("没有写职责"), Face.Note, Theme.Dim, wrap: true);
        (duty.MaxLines, duty.TextTrimming) = (2, TextTrimming.CharacterEllipsis);
        var change = ProposalDraft.Changes(proposed) ? Parts.Text(proposed["change"]["summary"].Str, Face.Note, ProposalDraft.Gone(proposed) ? Theme.Del : Theme.Dim, wrap: true) : null;
        var acts = Parts.Line(2);
        acts.VerticalAlignment = VerticalAlignment.Top;
        if (editing) acts.Children.Add(Act(L.Text("还原"), name, L.Text("放弃你的改动，按提议的样子保存"), () => draft.Edit(proposed, on: false)));
        else
        {
            acts.Children.Add(Act(L.Text("修改"), name, L.Text("保存前改它的名字、职责、分组或指令"), () => draft.Edit(proposed, on: true)));
            var see = Act(L.Text("指令"), name, L.Text("保存前看看它的指令"), () =>
            {
                open = !open;
                Draw();
            });
            see.Content = Parts.Line(4, Parts.Text(L.Text("指令"), Face.Note, Theme.Dim), Parts.Symbol(open ? Icon.ChevronUp : Icon.ChevronDown, 9, Theme.Faint));
            Microsoft.UI.Xaml.Automation.AutomationProperties.SetItemStatus(see, open ? L.Text("已展开") : L.Text("已收起"));
            acts.Children.Add(see);
        }
        return Parts.Row(10, 0, Parts.Column(2, title, duty, change), acts);
    }

    private static Button Act(string words, string name, string tip, Action click)
    {
        var button = Parts.Named(Parts.Link(words, click), L.Text($"{words}「{name}」"));
        ToolTipService.SetToolTip(button, tip);
        return button;
    }

    /// <summary>To read; a change that gives other instructions shows them over the ones it replaces.</summary>
    private StackPanel Instructions()
    {
        if (ProposalDraft.WasPrompt(proposed) is not { } was) return Parts.Column(0, Read(proposed["prompt"].Str));
        return Parts.Column(6, Parts.Text(L.Text("改成"), Face.Note, Theme.Dim), Read(proposed["prompt"].Str), Parts.Text(L.Text("原来的指令"), Face.Note, Theme.Dim), Read(was));
    }

    private static Border Read(string text)
    {
        var words = Parts.Text(text, Face.Note, wrap: true);
        words.IsTextSelectionEnabled = true;
        return new() { Child = new ScrollViewer { Content = words, MaxHeight = 220 }, Background = Theme.Up2, CornerRadius = Radius.Control, Padding = new(10) };
    }

    /// <summary>All of it as the person changes it; the service checks it on Create.</summary>
    private StackPanel Editor(Json now)
    {
        TextField Field(string label, string key, string hint = "", double? lines = null) => new(label, now[key].Str, typed => draft.Put(n, key, typed), hint, lines);
        var lead = new CheckBox { Content = Parts.Text(L.Text("可以担任负责人")), IsChecked = now["lead"].Truthy };
        // Not Click: a screen reader turns it without one.
        lead.Checked += (_, _) => draft.Put(n, "lead", true);
        lead.Unchecked += (_, _) => draft.Put(n, "lead", false);
        var editor = Parts.Column(12,
            Parts.FormField(L.Text("名字"), Field(L.Text("名字"), "name")),
            Parts.FormField(L.Text("职责"), Field(L.Text("职责"), "duty", L.Text("一句话说清它做什么"))),
            // One that always stays keeps its group.
            proposed["change"]["fixed"].Truthy ? null : Parts.FormField(L.Text("分组"), Field(L.Text("分组"), "group", L.Text("不分组"))),
            Parts.Named(lead, L.Text("可以担任负责人")),
            Parts.FormField(L.Text("指令"), Field(L.Text("指令"), "prompt", lines: 160)));
        editor.Margin = new(36, 0, 0, 0);
        return editor;
    }
}
