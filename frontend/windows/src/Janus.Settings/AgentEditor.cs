using Janus.Base;
using Janus.Design;
using Janus.State;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;

namespace Janus.Settings;

/// <summary>Add or edit an Agent: its kind, how it signs in, its keys and environment, who takes over when its quota is out, the runtime's command and the prompt of its own.</summary>
public sealed partial class AgentEditor : SheetFrame
{
    private readonly AppStore root;
    private readonly AgentsStore agents;
    private readonly AgentEdit edit;
    private readonly StackPanel form = new() { Spacing = 18 };
    /// <summary>The parts that follow what happens while it is open.</summary>
    private readonly Border source = new(), check = new(), signedIn = new();
    private TextField? id, environment;
    private TextBlock? folder, environmentHint;
    private (string Kind, string Auth)? shown;
    private bool showSource, advanced;

    public AgentEditor(AppStores stores, AgentSheet sheet) : this(stores, new AgentEdit(stores.Root, sheet)) { }

    private AgentEditor(AppStores stores, AgentEdit edit)
        : base(stores.Root, edit.Editing ? L.Text($"编辑 {edit.Draft["name"].Str}") : L.Text("添加 Agent"), edit.Editing ? L.Text("保存") : L.Text("创建"), () => edit.Save(stores.Agents),
            subtitle: edit.Editing ? L.CatalogText(edit.OfKind["desc"].Str) : "", lead: edit.Editing ? new AgentLogo(edit.Draft["kind"].Str, 28) : null, width: 640)
    {
        (root, agents, this.edit) = (stores.Root, stores.Agents, edit);
        advanced = edit.Draft["prompt"].Truthy || edit.Draft["commandPath"].Truthy;
        Form = form;
        Watch(edit, Follow, nameof(AgentEdit.Draft));
        Watch(edit, () => source.Child = Copied(), nameof(AgentEdit.Source));
        Watch(edit, () => { if (environmentHint is not null) environmentHint.Text = EnvironmentHint; }, nameof(AgentEdit.ValuesUnread));
        Watch(root, FollowAgent, nameof(AppStore.Setup));
        _ = edit.ReadValues();
        _ = edit.SuggestId();
    }

    private Json Draft => edit.Draft;

    /// <summary>The draft changed: another kind or another way to sign in is another form, and what the app itself wrote shows in the fields there are.</summary>
    private void Follow()
    {
        Dirty = edit.Dirty;
        var now = (Draft["kind"].Str, Draft["auth"].Str);
        if (shown != now)
        {
            shown = now;
            Lay();
            if (edit.Imports) _ = edit.ReadSource();
        }
        id?.Show(Draft["newId"].Str);
        environment?.Show(Draft["envText"].Str);
        if (folder is not null) folder.Text = Folder;
    }

    private void FollowAgent()
    {
        var now = edit.Now;
        var hint = now?["checkHint"] ?? Json.Null;
        check.Child = now is null || now["checks"].Array.Count == 0 ? null : Parts.Inset(Parts.Column(8,
            Parts.Row(8, 0, Parts.Text(L.Text("配置检查"), Face.NoteStrong), hint["text"].String is not { } said ? null
                : hint["check"].Truthy ? Parts.Link(said, () => _ = agents.Check(edit.Id)) : Parts.Text(said, Face.Note, Theme.Dim)), SettingsParts.Checks(now)));
        check.Visibility = check.Child is null ? Visibility.Collapsed : Visibility.Visible;
        var line = now?["loginLine"] ?? Json.Null;
        signedIn.Child = line.IsNull || !edit.Auth["login"].Truthy ? null : Parts.Line(6, Parts.Text(line["text"].Str, Face.Note, Theme.Dim, wrap: true),
            line["button"].String is { } start ? Parts.Link(start, () => _ = agents.Login(edit.Id)) : null);
        signedIn.Visibility = signedIn.Child is null ? Visibility.Collapsed : Visibility.Visible;
    }

    private void Lay()
    {
        // Each is in the old form still.
        foreach (var part in new[] { source, check, signedIn }) (part.Parent as Panel)?.Children.Remove(part);
        (id, environment, folder, environmentHint) = (null, null, null, null);
        form.Children.Clear();
        void Add(UIElement? part) { if (part is not null) form.Children.Add(part); }
        var k = edit.OfKind;
        // What this kind cannot do in Janus, as the server words it.
        if (k["note"].Truthy) Add(SettingsParts.Note(L.CatalogText(k["note"].Str), quiet: true));
        if (!edit.Editing)
            Add(Parts.FormField(L.Text("哪一种"), new ChoiceField(L.Text("哪一种"),
                [.. edit.Kinds.Select(t => new Option(t["id"].Str, L.CatalogText(t["name"].Str), L.CatalogText(t["desc"].Str), t["id"].Str))], Draft["kind"].Str, picked =>
                {
                    showSource = false;
                    edit.PickKind(picked);
                    _ = edit.SuggestId();
                })));
        Add(Names(k));
        var ways = k["auths"].Array;
        if (ways.Count > 0)
            Add(Parts.FormField(L.Text("认证"), new Segmented<string>(L.Text("认证"), ways.Select(w => (w["id"].Str, L.CatalogText(w["label"].Str))), edit.Auth["id"].Str, edit.PickAuth), L.CatalogText(edit.Auth["desc"].Str)));
        if (edit.Imports)
        {
            if (showSource) foreach (var f in edit.Auth["fields"].Array) Add(Input(f));
            Add(source);
        }
        else if (edit.ByEnvironment) Add(Environment(155));
        else foreach (var f in edit.Auth["fields"].Array) Add(Input(f));
        Add(signedIn);
        Add(check);
        Add(StandIn());
        Add(Parts.Fold(() => Parts.Text(L.Text("高级设置"), Face.NoteStrong), L.Text("高级设置"), advanced, open => advanced = open, () => Advanced(k)));
        FollowAgent();
    }

    private Grid Names(Json k)
    {
        var name = new TextField(L.Text("名称"), Draft["name"].Str, typed =>
        {
            edit.Write("name", typed);
            _ = edit.SuggestId();
        }, L.CatalogText(k["name"].Str));
        id = new TextField("ID", edit.Editing ? edit.Id : Draft["newId"].Str, edit.WriteId, "codex", mono: true) { Takes = !edit.Editing };
        folder = Parts.Text(Folder, Face.Fine, Theme.Dim, wrap: true);
        var both = new Grid { ColumnSpacing = 12 };
        both.ColumnDefinitions.Add(new());
        both.ColumnDefinitions.Add(new());
        var right = Parts.Column(5, Parts.FormField("ID", id), folder);
        Grid.SetColumn(right, 1);
        both.Children.Add(Parts.FormField(L.Text("名称"), name));
        both.Children.Add(right);
        if (edit.Editing) id = null;
        return both;
    }

    private string Folder => Path.Combine(root.Meta["agentsDir"].Str, edit.Editing ? edit.Id : Draft["newId"].Str);

    private StackPanel Input(Json f)
    {
        var (key, name) = (f["key"].Str, L.CatalogText(f["label"].Str));
        var hint = L.CatalogText(f["placeholder"].Str);
        UIElement field = f["type"].Str switch
        {
            "select" => new ChoiceField(name, [.. f["options"].Array.Select(o => new Option(o[0].Str, L.CatalogText(o[1].Str)))], Draft[key].Str, picked => edit.Write(key, picked)),
            "secret" => new SecretField(name, edit.Secret(key), typed => edit.WriteSecret(key, typed), edit.Now?["secretsSet"].Strings.Contains(key) == true ? L.Text("已保存，留空表示不修改") : hint),
            _ => new TextField(name, Draft[key].Str, typed =>
            {
                edit.Write(key, typed);
                if (edit.Imports) ReadSourceSoon();
            }, hint),
        };
        return Parts.FormField(f["required"].Truthy ? name : name + L.Text("（可选）"), field, L.CatalogText(f["help"].Str));
    }

    private int typing;

    /// <summary>Once the person stopped typing where to copy from.</summary>
    private async void ReadSourceSoon()
    {
        var mine = ++typing;
        await Task.Delay(250);
        if (mine == typing && IsLoaded) await edit.ReadSource();
    }

    private string EnvironmentHint => edit.ValuesUnread ? L.Text("只写变量名的行保留原值；删掉整行就移除。") : L.Text("每行一个 KEY=value，可以直接贴 export 行；写 KEY= 表示清空。");

    /// <summary>The environment lines: the whole form of a way to sign in that is set up by them (its example and template from the server), else an advanced setting.</summary>
    private StackPanel Environment(double height)
    {
        environment = new(L.Text("环境变量"), Draft["envText"].Str, typed => edit.Write("envText", typed), edit.ByEnvironment ? L.CatalogText(edit.Auth["placeholder"].Str) : "", height, mono: true);
        environmentHint = Parts.Text(EnvironmentHint, Face.Fine, Theme.Dim, wrap: true);
        Button? fill = null;
        if (edit.ByEnvironment && edit.Auth["template"].Truthy)
        {
            fill = Parts.Link(L.Text("填入模板"), () => _ = edit.FillTemplate());
            ToolTipService.SetToolTip(fill, L.Text("把模板中还没有填写的变量加到末尾，已填写的不变"));
        }
        return Parts.Column(5, Parts.FormField(L.Text("环境变量"), environment, accessory: fill), environmentHint);
    }

    /// <summary>What importing would copy, or why there is nothing to.</summary>
    private UIElement Copied()
    {
        Button? Elsewhere(string words) => showSource || edit.Auth["fields"].Array.Count == 0 ? null : Parts.Link(words, () =>
        {
            showSource = true;
            Lay();
        });
        if (edit.Source.Problem is { } problem) return ProblemView.Note(problem, root, edit.ReadSource, here: "agents");
        if (edit.Source.Value is not { } p) return Parts.Reading(L.Text("正在检查本机配置…"));
        var (files, env) = (p["files"].Array, p["env"].Array);
        if (files.Count == 0 && env.Count == 0) return SettingsParts.Note(L.Text($"在 {Format.Path(p["source"].Str)} 没有找到 {edit.OfKind["name"].Str} 的配置。"), Elsewhere(L.Text("更改来源")));
        // The link goes under a path that takes the whole line.
        var copied = new Flow { Across = 6, Children = { Parts.Text(L.Text($"从 {Format.Path(p["source"].Str)} 复制"), Face.NoteStrong, wrap: true) } };
        if (Elsewhere(L.Text("更改")) is { } change) copied.Children.Add(change);
        var all = Parts.Column(6, copied);
        foreach (var (what, note) in files.Select(f => (f["file"].Str, L.CatalogText(f["note"].Str))).Concat(env.Select(e => ("$" + e["name"].Str, L.Text("shell 环境变量")))))
            all.Children.Add(Parts.Row(8, 1, Parts.Text(what, Face.MonoText), Parts.Text(note, Face.Note, Theme.Faint)));
        return Parts.Inset(all);
    }

    /// <summary>Who goes on when its quota is out: nobody before the person is asked, or another Agent at once. One of the same kind can take the session itself over, so those come first.</summary>
    private StackPanel? StandIn()
    {
        var others = (root.Setup?.Agents ?? []).Where(a => a["id"].Str != edit.Id).OrderByDescending(a => a["kind"] == Draft["kind"]).ToList();
        if (others.Count == 0) return null;
        List<Option> choices = [new("", L.Text("先问我"), L.Text("停下来等你选换成谁，或者处理好额度")),
            .. others.Select(a => new Option(a["id"].Str, L.Text($"换成 {a["name"].Str}"), a["kind"] == Draft["kind"] ? L.Text("同一种，尽量接着原来的会话做") : L.Text("另开会话，带上之前做到哪里"), a["kind"].Str))];
        return Parts.FormField(L.Text("额度用完时"), new ChoiceField(L.Text("额度用完时"), choices, Draft["standIn"].Str, picked => edit.Write("standIn", picked)),
            L.Text("停下的只是用它的人。换成别的以后，数字员工和团队预设不变。"));
    }

    private StackPanel Advanced(Json k)
    {
        var path = k["commandPath"];
        var all = Parts.Column(18,
            path.Truthy ? Parts.FormField(L.Text("命令路径"), new TextField(L.Text("命令路径"), Draft["commandPath"].Str, typed => edit.Write("commandPath", typed),
                path["detected"].Truthy ? path["detected"].Str : path["placeholder"].Str, mono: true)) : null,
            Parts.FormField(L.Text("自定义提示词"), new TextField(L.Text("自定义提示词"), Draft["prompt"].Str, typed => edit.Write("prompt", typed), lines: 70),
                L.Text("放在数字员工指令前面一起注入（Claude Code 和 Pi 走系统提示，Codex 走开发者指令）。")),
            edit.ByEnvironment ? null : Environment(70));
        all.Padding = new(0, 8, 0, 0);
        return all;
    }
}
