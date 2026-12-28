using System.Globalization;
using Janus.Base;

namespace Janus.State;

/// <summary>A schedule by the clock while a form is open: a Loop's, or a routine's of the steward.</summary>
public sealed record ScheduleDraft
{
    /// <summary>The shapes of a schedule a form offers, in this order: the `kind` of the shape the server reads (`backend/crates/janus-model/src/schedule/words.rs`); `Called` is none, for a Loop that looks only
    /// when called.</summary>
    public enum Often { Minutes, Hours, Daily, Weekdays, Weekly, Monthly, Called, Cron }

    public static readonly Many<int> MinuteChoices = [5, 10, 15, 20, 30];
    public static readonly Many<int> HourChoices = [1, 2, 3, 4, 6, 8, 12];

    public Often When { get; init; } = Often.Daily;
    public int Minutes { get; init; } = 15;
    public int Hours { get; init; } = 1;
    public int Hour { get; init; } = 9;
    public int Minute { get; init; }
    /// <summary>0 is Sunday.</summary>
    public int Weekday { get; init; } = 1;
    public int MonthDay { get; init; } = 1;
    public string Cron { get; init; } = "";

    /// <summary>As it is written, with the shape the server reads in it (<paramref name="s"/>); null for one that looks only when called.</summary>
    public static ScheduleDraft Of(string? cron, Json s)
    {
        var draft = new ScheduleDraft();
        if (cron is null) return draft with { When = Often.Called };
        var often = s["kind"].Named(Often.Cron);
        return draft with
        {
            Cron = cron, When = often, Minutes = s["minutes"].Int ?? draft.Minutes, Hours = s["hours"].Int ?? draft.Hours, Hour = s["hour"].Int ?? draft.Hour, Minute = s["minute"].Int ?? draft.Minute,
            Weekday = often == Often.Weekly ? s["day"].Int ?? draft.Weekday : draft.Weekday, MonthDay = often == Often.Monthly ? s["day"].Int ?? draft.MonthDay : draft.MonthDay,
        };
    }

    /// <summary>Another shape of schedule. Writing the expression starts from the one the form said.</summary>
    public ScheduleDraft In(Often when) => this with { When = when, Cron = when == Often.Cron && Cron.Length == 0 ? Schedule ?? "" : Cron };

    /// <summary>The schedule as five fields of cron; null for one that looks only when called.</summary>
    public string? Schedule => When switch
    {
        Often.Minutes => Fields($"*/{Minutes} * * * *"),
        Often.Hours => Hours == 1 ? "0 * * * *" : Fields($"0 */{Hours} * * *"),
        Often.Daily => Fields($"{Minute} {Hour} * * *"),
        Often.Weekdays => Fields($"{Minute} {Hour} * * 1-5"),
        Often.Weekly => Fields($"{Minute} {Hour} * * {Weekday}"),
        Often.Monthly => Fields($"{Minute} {Hour} {MonthDay} * *"),
        Often.Cron => Cron.Trim(),
        _ => null,
    };

    private static string Fields(FormattableString cron) => cron.ToString(CultureInfo.InvariantCulture);

    /// <summary>A day of the week, 0 Sunday.</summary>
    public static string DayName(int day) => (day % 7) switch
    {
        0 => L.Text("周日"), 1 => L.Text("周一"), 2 => L.Text("周二"), 3 => L.Text("周三"), 4 => L.Text("周四"), 5 => L.Text("周五"), _ => L.Text("周六"),
    };
}
