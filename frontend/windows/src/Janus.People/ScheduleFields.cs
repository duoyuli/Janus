using Janus.Base;
using Janus.Design;
using Janus.State;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;

namespace Janus.People;

/// <summary>When something is done by the clock, in a form: the shape of the schedule, what that leaves to say, and when it comes round next, as the server reads it.</summary>
public sealed partial class ScheduleFields : UserControl
{
    private readonly AppStore store;
    private readonly Many<ScheduleDraft.Often> offered;
    private readonly Many<int> minutes;
    private readonly Action changed;
    private readonly KeyedPanel rows = new() { Spacing = 8 };
    private readonly Flow comes = new() { Across = 4, Down = 2, VerticalAlignment = VerticalAlignment.Center };
    /// <summary>「接下来：… ·」「…」, as the server writes when the schedule comes round, each time a piece that stays on one line; empty while unknown. Why it is none.</summary>
    private (Many<string> Next, string? Wrong) upcoming = ([], null);
    private int checks;
    private string? asked;
    private readonly bool made;

    /// <param name="changed">The person changed it, or the server said when it comes round: `Now` and `Blocked` are new.</param>
    public ScheduleFields(AppStore store, ScheduleDraft now, Many<ScheduleDraft.Often> offered, Many<int> minutes, Action changed)
    {
        (this.store, Now, this.offered, this.minutes, this.changed) = (store, now, offered, minutes, changed);
        IsTabStop = false;
        Content = rows;
        Lay();
        Check(TimeSpan.Zero);
        made = true;
    }

    public ScheduleDraft Now { get; private set; }

    /// <summary>Why it cannot be saved yet; null when it can.</summary>
    public string? Blocked => Now.Schedule is null || upcoming is { Next.Count: > 0, Wrong: null } ? null : upcoming.Wrong ?? L.Text("正在核对时间");

    private void Put(ScheduleDraft to)
    {
        Now = to;
        Tell();
        Check(TimeSpan.FromMilliseconds(250));
    }

    private void Tell()
    {
        Lay();
        // Whoever made it reads it themselves once they have it.
        if (made) changed();
    }

    private void Lay()
    {
        var now = Now;
        comes.Children.Clear();
        if (upcoming.Wrong is { } wrong) comes.Children.Add(Parts.Text(wrong, Face.Note, Theme.Del, wrap: true));
        else foreach (var time in upcoming.Next) comes.Children.Add(Parts.Text(time, Face.Note, Theme.Dim));
        // The parts of the time stay as they are while they are picked in; another shape brings its own.
        rows.Show([
            new("often", null, () => new ChoiceField(L.Text("什么时候"), [.. offered.Select(o => new Option(o.ToString(), Called(o)))], now.When.ToString(), o => Put(Now.In(Enum.Parse<ScheduleDraft.Often>(o))))),
            .. now.When == ScheduleDraft.Often.Called ? [] : new[] { new Keyed("finer", now.When, () => Parts.Row(10, 1, Finer(now), Detached(comes))) },
        ]);
    }

    private static T Detached<T>(T element) where T : FrameworkElement
    {
        if (element.Parent is Panel old) old.Children.Remove(element);
        return element;
    }

    private static string Called(ScheduleDraft.Often often) => often switch
    {
        ScheduleDraft.Often.Minutes => L.Text("每几分钟"), ScheduleDraft.Often.Hours => L.Text("每几小时"), ScheduleDraft.Often.Daily => L.Text("每天"), ScheduleDraft.Often.Weekdays => L.Text("工作日"),
        ScheduleDraft.Often.Weekly => L.Text("每周"), ScheduleDraft.Often.Monthly => L.Text("每月"), ScheduleDraft.Often.Called => L.Text("只在叫它时"), _ => L.Text("自定义"),
    };

    /// <summary>What the chosen shape still leaves to say: how many minutes or hours, which day, what time, or the expression itself.</summary>
    private FrameworkElement Finer(ScheduleDraft now)
    {
        StackPanel Time() => TimeFields.Of(now.Hour, now.Minute, (h, m) => Put(Now with { Hour = h, Minute = m }));
        return now.When switch
        {
            ScheduleDraft.Often.Minutes => One(L.Text("分钟"), minutes, now.Minutes, n => L.Text($"每 {n} 分钟"), n => Put(Now with { Minutes = n })),
            ScheduleDraft.Often.Hours => One(L.Text("小时"), ScheduleDraft.HourChoices, now.Hours, n => n == 1 ? L.Text("每小时") : L.Text($"每 {n} 小时"), n => Put(Now with { Hours = n })),
            ScheduleDraft.Often.Weekly => Parts.Line(8, One(L.Text("星期"), [1, 2, 3, 4, 5, 6, 0], now.Weekday, ScheduleDraft.DayName, n => Put(Now with { Weekday = n })), Time()),
            ScheduleDraft.Often.Monthly => Parts.Line(8, One(L.Text("日"), [.. Enumerable.Range(1, 31)], now.MonthDay, n => L.Text($"{n} 日"), n => Put(Now with { MonthDay = n })), Time()),
            ScheduleDraft.Often.Cron => new TextField(L.Text("cron 表达式"), now.Cron, text => Put(Now with { Cron = text }), L.Text("分 时 日 月 星期"), mono: true) { Width = 200 },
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
        var cron = Now.Schedule;
        if (cron == asked) return;
        asked = cron;
        var mine = ++checks;
        upcoming = ([], null);
        if (cron is { Length: > 0 })
        {
            Tell();
            await Task.Delay(after);
            if (mine != checks) return;
            var came = await store.Upcoming(cron);
            if (mine != checks) return;
            upcoming = came;
        }
        else if (cron is not null) upcoming = ([], L.Text("写一条 5 段的 cron 表达式：分 时 日 月 星期"));
        Tell();
    }
}
