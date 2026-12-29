using Janus.Base;
using Janus.Design;
using Janus.State;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Input;
using Windows.System;

namespace Janus.Employees;

/// <summary>What a digital employee is, to read and change: picture and group, name, what it is for, its instructions, who does the work and how, and what it may do. The settings' page shows it for
/// the one chosen, the sheet for a new one; both keep it in an `EmployeeEdit`.</summary>
internal sealed partial class EmployeeForm : View
{
    private readonly AppStore root;
    private readonly EmployeesStore store;
    private readonly EmployeeEdit edit;
    private readonly Action<string> look;
    private readonly TextField name, duty, prompt;
    private readonly KeyedPanel group = new(), underDuty = new() { Spacing = 8 }, underPrompt = new(), engine = new(), switches = new();
    /// <summary>What had the keyboard when saving began, and has it again after.</summary>
    private Control? before;

    /// <param name="look">Goes to another employee: the one who does much the same already.</param>
    public EmployeeForm(AppStore root, EmployeesStore store, EmployeeEdit edit, Action<string> look)
    {
        (this.root, this.store, this.edit, this.look) = (root, store, edit, look);
        name = Field("name", L.Text("名字"));
        duty = Field("duty", L.Text("职责"), L.Text("独立检查变更，寻找风险与反例"));
        prompt = Field("prompt", L.Text("指令"), L.Text("例如：先读相关代码和已有测试；重点检查边界条件、错误处理和测试覆盖。"), 120);
        var face = Popover.Under(Parts.Plain(L.Text("换头像"), () => { }), FacePicker.Room, close => new FacePicker(root, store, edit, close));
        ToolTipService.SetToolTip(face, L.Text("选张图片，也可以把图片拖到头像上"));
        Content = Parts.Column(18,
            Parts.Line(14, face, Parts.Line(8, Parts.Text(L.Text("分组"), color: Theme.Dim), group)),
            Parts.FormField(L.Text("名字"), name),
            Parts.Column(5, Parts.FormField(L.Text("职责"), duty), underDuty),
            Parts.Column(8, Parts.FormField(L.Text("指令"), prompt, L.Text("告诉它怎么做事，整个会话都有效。")), underPrompt),
            Parts.FormField(L.Text("由谁来做"), engine),
            switches);
        Watch(edit, Draw);
        Watch(root, Draw, nameof(AppStore.Setup));
    }

    private TextField Field(string key, string label, string hint = "", double? lines = null) => new(label, edit.Draft[key].Str, now => edit.Put(key, now), hint, lines);

    private void Draw()
    {
        _ = store.Judge(edit);
        if (edit.Saving && IsEnabled) before = XamlRoot is null ? null : FocusManager.GetFocusedElement(XamlRoot) as Control;
        var back = !edit.Saving && !IsEnabled;
        IsEnabled = !edit.Saving;
        if (back && before is { IsLoaded: true }) before.Focus(FocusState.Programmatic);

        var (draft, judged, agents) = (edit.Draft, edit.Judged, root.Setup?.Agents ?? []);
        foreach (var (field, key) in new[] { (name, "name"), (duty, "duty"), (prompt, "prompt") }) field.Show(draft[key].Str);
        name.Invalid = edit.Unnamed;
        group.Show([new("group", draft["group"], () => draft["fixed"].Truthy ? Kept(draft["group"].Str) : Group(draft["group"].Str))]);
        var similar = judged["similar"];
        underDuty.Show([new("similar", similar, () => Similar(similar)), .. SeedUpdate("duty", L.Text("默认职责有新版本。你改过这一项，所以升级时没有替换。"))]);
        underPrompt.Show(SeedUpdate("prompt", L.Text("默认指令有新版本。你改过这一项，所以升级时没有替换。")));
        engine.Show([new("engine", (agents, draft["agent"], draft["model"], draft["effort"], judged["permissions"], judged["others"]), () => Engine(agents, draft, judged))]);
        switches.Show(Switches(draft, judged));
    }

    /// <summary>The group of one that always stays: to read.</summary>
    private static TextBlock Kept(string group)
    {
        var words = Parts.Text(group);
        words.VerticalAlignment = VerticalAlignment.Center;
        ToolTipService.SetToolTip(words, L.Text("Janus 自带的，固定在这一组"));
        return words;
    }

    /// <summary>The group it is listed under: one there is, none, or a new one by its name.</summary>
    private Button Group(string now)
    {
        var button = Parts.Plain(L.Text("分组"), () => { });
        button.Content = Parts.Line(8, Parts.Text(AppStore.GroupTitle(now)), Parts.Symbol(Icon.ChevronDown, 10, Theme.Faint));
        ToolTipService.SetToolTip(button, L.Text("只用来归类，负责人看不到"));
        return Popover.Under(button, 240, close =>
        {
            void Take(string g)
            {
                close();
                edit.Put("group", g);
            }
            var list = Parts.Column(0);
            foreach (var g in (root.Setup?.Groups ?? []).Select(g => g.Name).Where(g => g.Length > 0).Append("")) list.Children.Add(PickList.Row(AppStore.GroupTitle(g), "", g == now, enabled: true, null, () => Take(g)));
            var written = "";
            var fresh = new TextField(L.Text("新的分组"), "", w => written = w, L.Text("新的分组")) { Margin = new(3) };
            fresh.KeyDown += (_, e) =>
            {
                if (e.Key != VirtualKey.Enter || string.IsNullOrWhiteSpace(written)) return;
                e.Handled = true;
                Take(written.Trim());
            };
            list.Children.Add(PickList.Divider());
            list.Children.Add(fresh);
            return list;
        });
    }

    /// <summary>Under what it is for: someone who does much the same, as the server finds, or how to put it.</summary>
    private FrameworkElement Similar(Json similar)
    {
        if (similar["line"].String is not { } line) return Parts.Text(L.Text("写它擅长什么、交付什么，负责人据此派活。"), Face.Note, Theme.Faint, wrap: true);
        return new Flow { Children = { Parts.Text(line, Face.Note, Theme.Faint, wrap: true), Parts.Link(L.Text("去看看"), () => look(similar["id"].Str)) } };
    }

    /// <summary>A default digital employee whose <paramref name="field"/> the person edited, when Janus ships newer default text for it: the new text, to take or to keep theirs.</summary>
    private IEnumerable<Keyed> SeedUpdate(string field, string note)
    {
        if (edit.Id.Length == 0 || edit.Draft["seedUpdates"][field].String is not { } text) yield break;
        yield return new("seed", text, () =>
        {
            var fresh = Parts.Text(text, Face.Note, Theme.Dim, wrap: true);
            fresh.IsTextSelectionEnabled = true;
            return Parts.Inset(Parts.Column(8, Parts.Text(note, Face.Note, wrap: true), Parts.Fold(() => Parts.Text(L.Text("查看新版"), Face.Note), L.Text("查看新版"), false, _ => { }, () => fresh),
                Parts.Line(8, Parts.Plain(L.Text("采用新版"), () => _ = store.TakeSeed(edit, field, adopt: true)), Parts.Plain(L.Text("保留我的"), () => _ = store.TakeSeed(edit, field, adopt: false)))));
        });
    }

    // MARK: Who does it

    private static bool Toggles(Json control) => control["type"].Str == "boolean";
    private static string Label(Json option) => option["name"].Str is { Length: > 0 } name ? name : option["value"].Str;

    /// <summary>The Agent it runs on, with what that Agent offers: its models, their levels, its permission modes and its other choices, all as the check read them.</summary>
    private StackPanel Engine(Many<Json> agents, Json draft, Json judged)
    {
        var agent = root.Agent(draft["agent"].Str);
        var options = agent?["options"] ?? Json.Null;
        var (models, efforts) = (options["model"], options["effortFor"]);
        // The levels the picked model offers, as the server reads them per model.
        var effort = efforts[draft["model"].Str];
        var choices = new Flow
        {
            Children =
            {
                new ChoiceField("Agent", [.. agents.Select(a => new Option(a["id"].Str, a["name"].Str, a["summary"].Str, a["kind"].Str))], draft["agent"].Str, edit.Bind, L.Text("选择 Agent")),
            },
        };
        if (models["options"].Array.Count > 0)
            choices.Children.Add(new ChoiceField(L.Text("模型"), [new("", L.Text("默认模型"), models["current"].Str), .. models["options"].Array.Select(Plain)], draft["model"].Str, m => edit.Pick(m, efforts)));
        if (effort["options"].Array.Count > 0)
            choices.Children.Add(new ChoiceField(L.Text("推理强度"), [new("", L.Text("推理默认"), effort["current"].Str), .. effort["options"].Array.Select(Plain)], draft["effort"].Str, e => edit.Put("effort", e)));
        List<Json> permissions = [.. judged["permissions"].Array.Where(x => !Toggles(x))];
        foreach (var x in permissions) choices.Children.Add(Control(x, named: false));
        foreach (var x in judged["others"].Array.Where(x => !Toggles(x))) choices.Children.Add(Control(x, named: true));
        var said = Parts.Column(4);
        if (agent is not null) foreach (var note in Notes(agent, judged, permissions)) said.Children.Add(note);
        return Parts.Column(8, choices, said);
    }

    private static Option Plain(Json o) => new(o["value"].Str, Label(o));

    /// <summary>One of the choices the Agent declares; <paramref name="named"/> when what is chosen does not say of what.</summary>
    private ChoiceField Control(Json x, bool named) => new(x["name"].Str, [.. x["options"].Array.Select(o => new Option(o["value"].Str, named ? L.Text($"{x["name"].Str}：{Label(o)}") : Label(o),
        o["value"] == x["default"] ? L.Text($"默认。{o["desc"].Str}") : o["desc"].Str, Widens: o["widens"].Truthy))], x["value"].Str, v => edit.Choose(x, v));

    /// <summary>Under those choices: what the permission chosen lets it do, or what the server says is still missing (a check that reads the models and modes).</summary>
    private IEnumerable<UIElement> Notes(Json agent, Json judged, List<Json> permissions)
    {
        foreach (var x in permissions)
            if (x["options"].Array.FirstOrDefault(o => o["value"] == x["value"]) is { } o && o["desc"].Truthy) yield return Parts.Text(L.Text($"{Label(o)}：{o["desc"].Str}"), Face.Note, Theme.Dim, wrap: true);
        foreach (var hint in new[] { agent["modelsHint"], agent["permissionsHint"] })
        {
            if (hint["text"].String is not { } text) continue;
            yield return hint["check"].Bool == true ? Parts.Link(text, () => _ = store.CheckAgent(agent["id"].Str)) : Parts.Text(text, Face.Note, Theme.Dim, wrap: true);
        }
        yield return !judged.IsNull && judged["permissions"].Array.Count == 0 && agent["permissionsHint"].IsNull
            ? Parts.Text(L.Text($"{agent["name"].Str} 没有权限模式：工具直接执行，不经审批，能改工作目录里的文件。"), Face.Note, Theme.Dim, wrap: true)
            : Parts.Text(L.Text("模型和权限有哪些，由 Agent 自己给出。它发来的审批和问题都进收件箱。"), Face.Note, Theme.Faint, wrap: true);
    }

    // MARK: What it may do

    private IEnumerable<Keyed> Switches(Json draft, Json judged)
    {
        var (lead, may) = (draft["lead"].Truthy, judged["canLead"].Truthy);
        // One that may no longer lead (its Agent changed) can still be switched off.
        yield return new("lead", (judged["leadNote"], lead, may), () => Turn(L.Text("可以担任负责人"), judged["leadNote"].Str, lead, on => edit.Put("lead", on), may || lead));
        yield return new("propose", draft["proposeEmployees"], () => Turn(L.Text("可以在对话里提议数字员工"), L.Text("聊着聊着帮你设计新的人，你看过、勾选后才创建"), draft["proposeEmployees"].Truthy,
            on => edit.Put("proposeEmployees", on)));
        yield return new("dispatch", draft["canDispatch"], () => Turn(L.Text("可以派活"), L.Text("在项目的对话里把事交给 Agent 或团队做，核对后合并、告诉你结果"), draft["canDispatch"].Truthy, on => edit.Put("canDispatch", on)));
        foreach (var x in judged["permissions"].Array.Concat(judged["others"].Array).Where(Toggles))
            yield return new("control " + x["id"].Str, x, () => Turn(x["name"].Str, x["desc"].Str, x["value"].Truthy, on => edit.Choose(x, on)));
    }

    private static Border Turn(string title, string detail, bool on, Action<bool> turned, bool takes = true) => Parts.Setting(title, detail, new Switch(title, on, turned) { Takes = takes });
}
