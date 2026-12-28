using Janus.Base;
using Janus.Design;
using Janus.People;
using Janus.State;
using Janus.Wire;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;

namespace Janus.Solos;

/// <summary>Make a Loop, or change one: its name, what it looks at each time, when, who watches and who gets what it finds.</summary>
public sealed partial class LoopEditor : SheetFrame
{
    /// <summary>The form as it is and as it was, held apart from the sheet so its actions can be made before it is.</summary>
    private sealed class Held(LoopDraft draft)
    {
        public LoopDraft Was { get; } = draft;
        public LoopDraft Now { get; set; } = draft;
    }

    private static readonly LoopDraft.Often[] Often = Enum.GetValues<LoopDraft.Often>();

    private readonly AppStores stores;
    private readonly Loop? loop;
    private readonly Held form;
    private readonly KeyedPanel when = new() { Spacing = 8 }, by = new(), to = new() { Spacing = 8 };
    private readonly TextBlock comes = Parts.Text("", Face.Note, Theme.Dim, wrap: true);
    /// <summary>「接下来：…」, as the server writes when the schedule comes round; empty while unknown. Why it is none.</summary>
    private (string Next, string? Wrong) upcoming = ("", null);
    private int checks;
    private string? asked;

    private AppStore Store => stores.Root;

    public LoopEditor(AppStores stores, LoopSheet sheet) : this(stores, sheet, new Held(Start(stores.Root, sheet))) { }

    private static LoopDraft Start(AppStore store, LoopSheet sheet)
    {
        var project = store.Project(sheet.Project);
        return sheet.Loop is { } loop ? LoopDraft.Of(loop, project) : LoopDraft.New(project, project?.Who is { } who ? store.CrewOf(who)?.Lead : null);
    }

    private LoopEditor(AppStores stores, LoopSheet sheet, Held form) : base(stores.Root, sheet.Loop is null ? L.Text("新建值班") : L.Text("修改值班"),
        sheet.Loop is null ? L.Text("创建并马上看一次") : L.Text("保存"), () => Save(stores, sheet, form, wakeNow: sheet.Loop is null ? true : null), Subtitle(stores.Root, sheet), width: 640)
    {
        (this.stores, this.form, loop) = (stores, form, sheet.Loop);
        var now = form.Now;
        var prompt = new TextField(L.Text("看什么，遇到什么情况怎么办"), now.Prompt, text => Put(d => d with { Prompt = text }), L.Text("每次都照这段话看。写清楚看哪里、什么情况派出去、什么情况问你。"), lines: 104);
        var examples = new Flow { Across = 6, Children = { Parts.Text(L.Text("从示例开始："), Face.Note, Theme.Faint) } };
        foreach (var (name, text) in Examples())
        {
            var example = Parts.Link(name, () =>
            {
                prompt.Show(text);
                Put(d => d with { Prompt = text });
            });
            ToolTipService.SetToolTip(example, text);
            examples.Children.Add(example);
        }
        Form = Parts.Column(18,
            Parts.FormField(L.Text("名字"), new TextField(L.Text("名字"), now.Name, text => Put(d => d with { Name = text }), L.Text("比如：看 CI。不写就用下面的第一行"))),
            Parts.FormField(L.Text("看什么，遇到什么情况怎么办"), Parts.Column(6, prompt, examples)), when, by, to);
        // A new one can also be made without starting it.
        if (loop is null) Second(L.Text("只创建"), () => Save(stores, sheet, form, wakeNow: false));
        Watch(stores.Loops, Lay, nameof(LoopsStore.Zone));
        Check(TimeSpan.Zero);
    }

    private static async Task Save(AppStores stores, LoopSheet sheet, Held form, bool? wakeNow)
    {
        // Only a new one is told whether to look at once.
        var body = wakeNow is { } wake ? form.Now.Body.With("wakeNow", wake) : form.Now.Body;
        if (await stores.Loops.Save(sheet.Project, sheet.Loop, body)) stores.Root.CloseSheet();
    }

    private static string Subtitle(AppStore store, LoopSheet sheet)
    {
        var how = L.Text($"在 {store.Project(sheet.Project)?.Name ?? ""} 里按时间看一眼。按约定它自己不改文件，要改的事派出去。");
        return sheet.Loop is { WatchesFiles: false } ? L.Text($"{how}这里不是 Git 仓库，它真改了什么 Janus 看不出来。") : how;
    }

    /// <summary>Ready-made ones: a name for the button and the whole of what it fills in.</summary>
    private static (string, string)[] Examples() =>
    [
        (L.Text("分拣 GitHub issue"), L.Text("用 gh 看 <owner/repo> 新开和有更新的 issue。能复现的 bug 和范围清楚的需求派出去做，key 用 github:<owner/repo>#<编号>；只是提问的，直接在 issue 下回答；需求不清楚的问我。")),
        (L.Text("每天看 CI"), L.Text("看 <owner/repo> 主分支最近的 CI。有失败就找出原因：能修的派出去修，key 用 ci:<运行编号>；偶发的先记下来，连续出现再派。")),
        (L.Text("盯依赖更新"), L.Text("看项目的依赖有没有新版本。补丁版本直接派出去升级；大版本先读更新说明，有破坏性改动的问我。key 用 dep:<包名>@<版本>。")),
    ];

    private void Put(Func<LoopDraft, LoopDraft> change)
    {
        form.Now = change(form.Now);
        Lay();
        Check(TimeSpan.FromMilliseconds(250));
    }

    private void Lay()
    {
        var now = form.Now;
        Dirty = now != form.Was;
        Blocked = now.Missing ?? (now.Schedule is null || upcoming is { Next.Length: > 0, Wrong: null } ? null : upcoming.Wrong ?? L.Text("正在核对时间"));
        (comes.Text, comes.Foreground) = (upcoming.Wrong ?? upcoming.Next, upcoming.Wrong is null ? Theme.Dim : Theme.Del);
        // The parts of the time stay as they are while they are picked in; another shape brings its own.
        when.Show([
            new("often", null, () => Parts.FormField(L.Text("什么时候"), new ChoiceField(L.Text("什么时候"), [.. Often.Select(o => new Option(o.ToString(), Called(o)))], now.When.ToString(),
                o => Put(d => d.In(Enum.Parse<LoopDraft.Often>(o)))))),
            .. now.When == LoopDraft.Often.Called ? [] : new[] { new Keyed("finer", now.When, () => Parts.Row(10, 1, Finer(now), Detached(comes))) },
            new("hint", (now.When == LoopDraft.Often.Called, stores.Loops.Zone), () => Parts.Text(now.When == LoopDraft.Often.Called ? L.Text("你点「现在看一次」或和它说话时才看。它也能自己约一次。")
                : L.Text($"按 {stores.Loops.Zone} 的时间，在设置 › 通用里改。上次没看完就顺延；电脑睡着错过的，醒来补一次。它也能自己另约时间。"), Face.Fine, Theme.Dim, wrap: true)),
        ]);
        var other = loop is not null && now.By != form.Was.By;
        by.Show([
            new("who", null, () => Parts.FormField(L.Text("谁来值班"), new WhoField(Store, L.Text("谁来值班"), now.By is { } one ? new Who.Single(one) : null, who => Put(d => d with { By = (who as Who.Single)?.One }), teams: false))),
            .. other ? new[] { new Keyed("anew", null, () => Parts.Text(L.Text("换了人以后，下次开工是一个新的会话，会带上之前的对话。"), Face.Fine, Theme.Dim, wrap: true)) } : [],
        ]);
        to.Show([
            new("finds", null, () => Parts.FormField(L.Text("发现要改的，交给"), new Segmented<LoopDraft.Finds>(L.Text("发现要改的，交给"),
                [(LoopDraft.Finds.Told, L.Text("只告诉我")), (LoopDraft.Finds.Own, L.Text("值班的人自己开一个")), (LoopDraft.Finds.Other, L.Text("另选人或团队"))], now.To, f => Put(d => d with { To = f })))),
            .. now.To == LoopDraft.Finds.Other ? new[] { new Keyed("other", null, () => new WhoField(Store, L.Text("发现要改的，交给"), now.Other, who => Put(d => d with { Other = who }))) } : [],
        ]);
    }

    private static T Detached<T>(T element) where T : FrameworkElement
    {
        if (element.Parent is Panel old) old.Children.Remove(element);
        return element;
    }

    private static string Called(LoopDraft.Often often) => often switch
    {
        LoopDraft.Often.Minutes => L.Text("每几分钟"), LoopDraft.Often.Hours => L.Text("每几小时"), LoopDraft.Often.Daily => L.Text("每天"), LoopDraft.Often.Weekdays => L.Text("工作日"),
        LoopDraft.Often.Weekly => L.Text("每周"), LoopDraft.Often.Monthly => L.Text("每月"), LoopDraft.Often.Called => L.Text("只在叫它时"), _ => L.Text("自定义"),
    };

    /// <summary>What the chosen shape still leaves to say: how many minutes or hours, which day, what time, or the expression itself.</summary>
    private FrameworkElement Finer(LoopDraft now)
    {
        StackPanel Time() => TimeFields.Of(now.Hour, now.Minute, (h, m) => Put(d => d with { Hour = h, Minute = m }));
        return now.When switch
        {
            LoopDraft.Often.Minutes => One(L.Text("分钟"), LoopDraft.MinuteChoices, now.Minutes, n => L.Text($"每 {n} 分钟"), n => Put(d => d with { Minutes = n })),
            LoopDraft.Often.Hours => One(L.Text("小时"), LoopDraft.HourChoices, now.Hours, n => n == 1 ? L.Text("每小时") : L.Text($"每 {n} 小时"), n => Put(d => d with { Hours = n })),
            LoopDraft.Often.Weekly => Parts.Line(8, One(L.Text("星期"), [1, 2, 3, 4, 5, 6, 0], now.Weekday, LoopDraft.DayName, n => Put(d => d with { Weekday = n })), Time()),
            LoopDraft.Often.Monthly => Parts.Line(8, One(L.Text("日"), [.. Enumerable.Range(1, 31)], now.MonthDay, n => L.Text($"{n} 日"), n => Put(d => d with { MonthDay = n })), Time()),
            LoopDraft.Often.Cron => new TextField(L.Text("cron 表达式"), now.Cron, text => Put(d => d with { Cron = text }), L.Text("分 时 日 月 星期"), mono: true) { Width = 200 },
            _ => Time(),
        };
    }

    private static ComboBox One(string label, Many<int> all, int now, Func<int, string> name, Action<int> pick)
    {
        var box = Parts.Named(new ComboBox { ItemsSource = all.Select(name).ToList(), SelectedIndex = all.ToList().IndexOf(now) }, label);
        box.SelectionChanged += (_, _) => { if (box.SelectedIndex >= 0) pick(all[box.SelectedIndex]); };
        return box;
    }

    /// <summary>Ask the server when the schedule comes round, a moment after the person stops changing it.</summary>
    private async void Check(TimeSpan after)
    {
        var cron = form.Now.Schedule;
        if (cron == asked) return;
        asked = cron;
        var mine = ++checks;
        upcoming = ("", null);
        if (cron is { Length: > 0 })
        {
            Lay();
            await Task.Delay(after);
            if (mine != checks) return;
            var came = await stores.Loops.Preview(cron);
            if (mine != checks) return;
            upcoming = came;
        }
        else if (cron is not null) upcoming = ("", L.Text("写一条 5 段的 cron 表达式：分 时 日 月 星期"));
        Lay();
    }
}
