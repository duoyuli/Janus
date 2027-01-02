using Janus.Base;
using Janus.Design;
using Janus.State;
using Janus.Wire;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;

namespace Janus.Steward;

/// <summary>Settings › 管家: what is set about the steward as a whole: its name, its model and how hard it thinks, the chat channels, how the wiki is kept, and privacy. Every line and choice is the server's view;
/// each part saves on its own.</summary>
public sealed partial class StewardSettings : View
{
    private readonly StewardStore store;
    private readonly KeyedPanel body = new();
    private StewardForm? form;
    /// <summary>Counts what the server did not take: the control is made again with what is saved.</summary>
    private int refused;

    public StewardSettings(StewardStore store)
    {
        this.store = store;
        Content = Parts.Page(L.Text("管家"), body);
        Watch(store, Draw, nameof(StewardStore.Read));
        Watch(store, Seek, nameof(StewardStore.ChannelsSought), nameof(StewardStore.Read));
        Loaded += (_, _) => Seek();
        Watch(store.Root, Section, nameof(AppStore.SettingsSection));
        _ = store.Load();
    }

    /// <summary>Bring the part asked for on screen, once it is there.</summary>
    private void Section()
    {
        if (store.Root.SettingsSection is not SettingsSection.StewardPrivacy || !IsLoaded || store.View is null) return;
        store.Root.TakeSection();
        body.Of("privacy")?.StartBringIntoView(new() { VerticalAlignmentRatio = 0, AnimationDesired = false });
    }

    private void Draw()
    {
        if (store.View is not { } view)
        {
            form = null;
            body.Show([new("reading", store.Read, () => Parts.Loaded(store.Read, store.Root, store.Load, _ => new Border()))]);
            return;
        }
        var setup = view.Setup;
        form ??= new(store, setup);
        body.Show([
            new("name", (setup.Name, view.Name, refused), () => Called(setup.Name, view.Name)),
            new("model", null, () => Parts.Block(L.Text("模型"), form, note: L.Text("它读到的内容会发给这个接口。它不用你的 Claude 或 Codex 账号。"))),
            new("thinking", (setup.Thinkings, setup.Thinking, setup.ThinkingNote, refused), () => Parts.Setting(L.Text("思考级别"), setup.ThinkingNote,
                setup.Thinkings.Count == 0 ? null : Choice(L.Text("思考级别"), setup.Thinkings.Select(t => new Option(t.Id, t.Label)), setup.Thinking, v => ("thinking", v)))),
            new("channels", view.Channels.Line, () => Parts.Block(L.Text("聊天渠道"), new ChannelsSection(store), note: view.Channels.Line)),
            new("wiki", null, () => Parts.Block("Wiki", new Border())),
            .. view.Keeping is var (organize, revisit) ? [
                new("organize", (setup.OrganizeChoices, setup.OrganizeMinutes, view.Wiki.Line, organize, refused), () => Parts.Setting(L.Text("多久归纳一次"), string.Join('\n', new[] { view.Wiki.Line, organize }.Where(s => s.Length > 0)), Choice(L.Text("多久归纳一次"),
                    setup.OrganizeChoices.Select(c => new Option($"{c.Minutes}", c.Label)), $"{setup.OrganizeMinutes}", v => ("organizeMinutes", int.Parse(v, System.Globalization.CultureInfo.InvariantCulture))))),
                new("revisit", (setup.RevisitChoices, setup.RevisitAt, revisit, refused), () => Parts.Setting(L.Text("几点回看"), revisit,
                    Choice(L.Text("几点回看"), setup.RevisitChoices.Select(c => new Option(c.Id, c.Label)), setup.RevisitAt, v => ("revisitAt", v)))),
            ] : Array.Empty<Keyed>(),
            new("sync", null, () => new WikiSync(store)),
            new("privacy", null, () => Parts.Block(L.Text("隐私"), new Border())),
            new("about", (setup.AboutYou, refused), () => Parts.Setting(setup.AboutYou.Label, setup.AboutYou.Note, new Switch(setup.AboutYou.Label, setup.AboutYou.On, on => Save(("aboutYou", on))))),
            new("me", setup.Known, () => new StewardMe(store, setup.Known)),
            new("consent", (setup.Consented, setup.WithdrawNote, setup.ActsNote), () => Consent(setup)),
            new("forget", null, () => Parts.Setting(L.Text("全部删除"), L.Text("模型设置、密钥、信息源、收进来的内容、存下的会话、Wiki、跟进、简报、对话和操作记录都删掉，找不回来。"), Parts.Danger(L.Text("全部删除…"), () => _ = store.Forget()))),
        ]);
        Section();
    }

    /// <summary>The person came for the chat channels: it goes to the top of what is seen.</summary>
    private void Seek()
    {
        if (!store.ChannelsSought || !IsLoaded || body.Of("channels") is not FrameworkElement section) return;
        store.ChannelsSought = false;
        section.UpdateLayout();
        section.StartBringIntoView(new() { VerticalAlignmentRatio = 0, AnimationDesired = false });
    }

    private ChoiceField Choice(string label, IEnumerable<Option> options, string chosen, Func<string, (string, Json)> setting) =>
        new(label, [.. options], chosen, v => Save(setting(v)), L.Text("选一个"));

    private async void Save((string, Json) setting)
    {
        if (await store.Save(setting)) return;
        refused++;
        Draw();
    }

    /// <summary>What the person calls it: the sidebar and its page say it, and so does it. Saved as the field is left.</summary>
    private Border Called(string saved, string shown)
    {
        var typed = saved;
        void Keep()
        {
            if (typed.Trim() == saved) return;
            // Enter keeps it, and leaving the field after finds nothing more to keep.
            saved = typed.Trim();
            Save(("name", saved));
        }
        var field = new TextField(L.Text("名字"), saved, t => typed = t, shown, enter: Keep) { Width = 180 };
        field.LostFocus += (_, _) => Keep();
        return Parts.Setting(L.Text("名字"), L.Text("侧栏和页面上都用它，它也这么称呼自己；留空用默认的。"), field);
    }

    /// <summary>What the consent covers, with where it stands.</summary>
    private Border Consent(StewardSetup setup)
    {
        var agreed = setup.Consented is not null;
        var stands = setup.Consented is { } at ? L.Text($"{at} 同意的；撤回后管家停下。") + setup.WithdrawNote : L.Text("还没同意，管家不收集也不干活。");
        Button turn = null!;
        turn = Parts.Plain(agreed ? L.Text("撤回") : L.Text("同意"), () => _ = StewardParts.Once(turn, () => store.Consent(!agreed)));
        return Parts.Setting(L.Text("读取并发给模型"), $"{stands}\n{setup.ActsNote}", turn);
    }
}

/// <summary>Who the steward knows the person to be: what their accounts say, and the names and addresses they added, each to remove; a field adds one.</summary>
internal sealed partial class StewardMe : UserControl
{
    public StewardMe(StewardStore store, Many<StewardSetup.Me> known)
    {
        IsTabStop = false;
        var mine = known.Where(m => !m.Auto).Select(m => m.Text).ToList();
        var marks = new Flow { Across = 6 };
        foreach (var me in known)
            marks.Children.Add(StewardParts.Mark(Parts.Row(8, 0, StewardParts.Readable(me.Text, Face.Note),
                me.Auto ? Parts.Text(me.From, Face.Note, Theme.Faint) : StewardParts.Link(L.Text("去掉"), L.Text($"去掉 {me.Text}"), () => store.SaveMe(mine.Where(n => n != me.Text))))));
        var typed = "";
        TextField field = null!;
        Button add = null!;
        async Task Add()
        {
            if (typed.Trim() is { Length: > 0 } name && await store.SaveMe(mine.Append(name))) field.Show(typed = "");
        }
        void Go() => _ = StewardParts.Once(add, Add);
        add = Parts.Plain(L.Text("添加"), Go);
        field = new(L.Text("加一个邮箱或名字"), "", t => typed = t, L.Text("加一个邮箱或名字"), enter: Go) { Width = 260 };
        Content = Parts.Lined(Parts.Column(10, Lines.Two(L.Text("这些都是我"), L.Text("管家靠它们分清你说的、你答应的和别人对你说的。连接的账号自动加上；工作邮箱、常用的称呼可以自己加。")),
            known.Count == 0 ? null : marks, Parts.Line(8, field, add)));
    }
}
