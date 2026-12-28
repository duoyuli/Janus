using Janus.Base;
using Janus.Wire;

namespace Janus.State;

/// <summary>A Loop while its form is open.</summary>
public sealed record LoopDraft
{
    /// <summary>Who gets what it finds: nobody but the person, whoever watches, or someone picked.</summary>
    public enum Finds { Told, Own, Other }

    public string Name { get; init; } = "";
    public string Prompt { get; init; } = "";
    /// <summary>Who watches; null until someone is picked.</summary>
    public One? By { get; init; }
    public Finds To { get; init; }
    /// <summary>Who gets them when that is `Other`; kept while another choice is looked at.</summary>
    public Who? Other { get; init; }
    /// <summary>When it looks.</summary>
    public ScheduleDraft When { get; init; } = new();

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
        return new() { Name = loop.Name, Prompt = loop.Prompt, By = loop.By, To = to, Other = to == Finds.Other ? loop.To : project?.Who, When = ScheduleDraft.Of(loop.Cron, loop.Shape) };
    }

    /// <summary>What saving it sends (`LoopInput`): `to` always, null for only the person.</summary>
    public Json Body
    {
        get
        {
            var to = To switch { Finds.Own => By is { } by ? new Who.Single(by) : null, Finds.Other => Other, _ => null };
            return Json.Of(("name", Name), ("prompt", Prompt), ("by", By?.Json ?? Json.Null), ("to", to?.Json ?? Json.Null), ("schedule", When.Schedule is { } cron ? Json.Of(("cron", cron)) : Json.Null));
        }
    }

    /// <summary>What is still to fill in; null when only the schedule is left to check.</summary>
    public string? Missing => string.IsNullOrWhiteSpace(Prompt) ? L.Text("先写看什么") : By is null ? L.Text("先选谁来值班") : To == Finds.Other && Other is null ? L.Text("先选交给谁") : null;
}
