using Janus.Base;

namespace Janus.Wire;

/// <summary>A period the usage can cover, in the person's calendar (the service works out its days).</summary>
public enum UsagePeriod { Week, Days30, ThisMonth, LastMonth }

/// <summary>One Agent in the usage, or one of its models.</summary>
/// <param name="Agent">The Agent's id, for its mark; empty for a model.</param>
/// <param name="Total">Its tokens, for the length of its bar; null when none were reported.</param>
/// <param name="Cost">What the Agent itself reported it cost, when it did.</param>
public sealed record UsageGroup(string Agent, string Name, double? Total, string? Cost, string Tokens, string? Estimate, string Help, Many<UsageGroup> Models)
{
    /// <summary><paramref name="j"/> as the summary words it, <paramref name="counted"/> the same in numbers: the service words them in the order it counted them.</summary>
    internal static UsageGroup Of(Json j, string name, Json counted) => new(counted["id"].Str, name, counted["tokens"]["total"].Double, j["cost"].String, j["amount"]["tokens"].Str,
        j["amount"]["estimate"].String, j["amount"]["help"].Str, [.. j["models"].Array.Zip(counted["models"].Array, (m, n) => Of(m, m["model"].Str, n))]);
}

/// <summary>A period's usage, worded by the service (`GET /api/usage`, `backend/crates/janus-agents/src/usage/view.rs`). What the Agents reported it cost stays apart from the estimate at list
/// prices, which is only for reference.</summary>
public sealed class UsageSummary(Json j) : Served(j)
{
    private Json Said => Json["summary"];

    public string Headline => Said["headline"].Str;
    public string HeadlineCaption => Said["headlineCaption"].Str;
    public string HeadlineDetail => Said["headlineDetail"].Str;
    public string HeadlineHelp => Said["headlineHelp"].Str;
    public Many<UsageGroup> Groups { get; } = [.. j["summary"]["groups"].Array.Zip(j["usage"]["agents"].Array, (g, n) => UsageGroup.Of(g, g["name"].Str, n))];
    /// <summary>What it covers, then what was used, then the totals with their parts.</summary>
    public Many<(string Label, string Value)> Lines { get; } =
        [.. new[] { "meta", "stats", "totals" }.SelectMany(part => j["summary"][part].Array).Select(l => (l["label"].Str, l["value"].Str))];
    public IReadOnlyList<string> Notes => Said["notes"].Strings;
    /// <summary>All of it as plain text, to copy.</summary>
    public string Text => Said["text"].Str;
}
