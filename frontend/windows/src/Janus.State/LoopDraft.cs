using System.Globalization;
using Janus.Base;
using Janus.Wire;

namespace Janus.State;

/// <summary>A Loop while its form is open.</summary>
public sealed record LoopDraft
{
    /// <summary>The shapes of a schedule the form offers, in this order: the `kind` of the server's `scheduleShape`; `Called` is one that looks only when called.</summary>
    public enum Often { Minutes, Hours, Daily, Weekdays, Weekly, Monthly, Called, Cron }

    /// <summary>Who gets what it finds: nobody but the person, whoever watches, or someone picked.</summary>
    public enum Finds { Told, Own, Other }

    public static readonly Many<int> MinuteChoices = [5, 10, 15, 20, 30];
    public static readonly Many<int> HourChoices = [1, 2, 3, 4, 6, 8, 12];

    public string Name { get; init; } = "";
    public string Prompt { get; init; } = "";
    /// <summary>Who watches; null until someone is picked.</summary>
    public One? By { get; init; }
    public Finds To { get; init; }
    /// <summary>Who gets them when that is `Other`; kept while another choice is looked at.</summary>
    public Who? Other { get; init; }
    public Often When { get; init; } = Often.Daily;
    public int Minutes { get; init; } = 15;
    public int Hours { get; init; } = 1;
    public int Hour { get; init; } = 9;
    public int Minute { get; init; }
    /// <summary>0 is Sunday.</summary>
    public int Weekday { get; init; } = 1;
    public int MonthDay { get; init; } = 1;
    public string Cron { get; init; } = "";

    /// <summary>A new one: whoever is in charge of the project's work watches, and hands what they find to whom it goes to.</summary>
    /// <param name="lead">Who leads the team that work goes to, if it goes to one.</param>
    public static LoopDraft New(Project? project, One? lead)
    {
        var by = project?.Who is Who.Single(var one) ? one : lead;
        return new() { By = by, Other = project?.Who, To = project?.Who is not { } who ? Finds.Told : by is { } b && who == new Who.Single(b) ? Finds.Own : Finds.Other };
    }

    public static LoopDraft Of(Loop loop, Project? project)
    {
        var to = loop.To is not { } who ? Finds.Told : loop.By is { } by && who == new Who.Single(by) ? Finds.Own : Finds.Other;
        var draft = new LoopDraft { Name = loop.Name, Prompt = loop.Prompt, By = loop.By, To = to, Other = to == Finds.Other ? loop.To : project?.Who };
        if (loop.Cron is not { } cron) return draft with { When = Often.Called };
        var s = loop.Shape;
        var often = s["kind"].Named(Often.Cron);
        return draft with
        {
            Cron = cron, When = often, Minutes = s["minutes"].Int ?? draft.Minutes, Hours = s["hours"].Int ?? draft.Hours, Hour = s["hour"].Int ?? draft.Hour, Minute = s["minute"].Int ?? draft.Minute,
            Weekday = often == Often.Weekly ? s["day"].Int ?? draft.Weekday : draft.Weekday, MonthDay = often == Often.Monthly ? s["day"].Int ?? draft.MonthDay : draft.MonthDay,
        };
    }

    /// <summary>Another shape of schedule. Writing the expression starts from the one the form said.</summary>
    public LoopDraft In(Often when) => this with { When = when, Cron = when == Often.Cron && Cron.Length == 0 ? Schedule ?? "" : Cron };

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

    /// <summary>What saving it sends (`LoopInput`): `to` always, null for only the person.</summary>
    public Json Body
    {
        get
        {
            var to = To switch { Finds.Own => By is { } by ? new Who.Single(by) : null, Finds.Other => Other, _ => null };
            return Json.Of(("name", Name), ("prompt", Prompt), ("by", By?.Json ?? Json.Null), ("to", to?.Json ?? Json.Null), ("schedule", Schedule is { } cron ? Json.Of(("cron", cron)) : Json.Null));
        }
    }

    /// <summary>What is still to fill in; null when only the schedule is left to check.</summary>
    public string? Missing => string.IsNullOrWhiteSpace(Prompt) ? L.Text("先写看什么") : By is null ? L.Text("先选谁来值班") : To == Finds.Other && Other is null ? L.Text("先选交给谁") : null;

    /// <summary>A day of the week, 0 Sunday.</summary>
    public static string DayName(int day) => (day % 7) switch
    {
        0 => L.Text("周日"), 1 => L.Text("周一"), 2 => L.Text("周二"), 3 => L.Text("周三"), 4 => L.Text("周四"), 5 => L.Text("周五"), _ => L.Text("周六"),
    };
}
