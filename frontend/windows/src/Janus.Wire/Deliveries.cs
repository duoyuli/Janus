using Janus.Base;

namespace Janus.Wire;

/// <summary>The card of a published version, as the server words it.</summary>
public sealed class ArtifactLine(Json j) : Served(j)
{
    public string Artifact { get; } = j["artifact"].Str;
    public int Version { get; } = j["version"].Int ?? 1;
    public string Title { get; } = j["title"].Str;
    public string Description { get; } = j["description"].Str;
    public string Meta { get; } = j["meta"].Str;
    /// <summary>Said once a newer version came; empty while this is the newest.</summary>
    public string Status { get; } = j["status"].Str;
}

/// <summary>An artifact's links for other devices, each with the network it is for (`GET …/artifacts/{id}/devices`).</summary>
public sealed class ArtifactLinks(Json j) : Served(j)
{
    public sealed record Link(string Network, string Host, string Url);

    public string About { get; } = j["about"].Str;
    public Many<Link> List { get; } = [.. j["list"].Array.Select(l => new Link(l["network"].Str, l["host"].Str, l["url"].Str))];
}

/// <summary>A run's latest delivery and its review, as the view has them (`backend/crates/janus-view/src/review.rs`): the stage, the colors and the words are the server's.</summary>
public sealed class Delivery : Served
{
    private Delivery(Json last, Json review, Json page, Json cards, int count, bool live) : base(Json.List([last, review, page, cards, count, live]))
    {
        var d = last["d"];
        (N, Count, Seq, At) = (last["n"].Int ?? 1, count, last["seq"].Int ?? 0, last["ts"].Double ?? 0);
        (Headline, Summary) = (d["headline"].Str, d["summary"].Str);
        (Changed, Suggestions) = ([.. d["changed"].Strings], [.. d["sharedContextSuggestions"].Strings]);
        (Full, MergeWaits, Held) = (review["full"].Truthy, review["mergeWaits"].Truthy, live && review["stage"].Str == "held");
        Waits = review["tone"].Named(Tone.Gray) is Tone.Red or Tone.Amber;
        (MergeNote, Asked) = ([.. review["mergeNote"].Strings], review["asked"].Str);
        (Unresolved, CritiqueNote) = (review["unresolved"].Str, review["critiqueNote"].Str);
        (Line, ResultHeading, DecisionsHeading) = (page["reviewLine"].Str, page["headings"]["result"].Str, page["headings"]["decisions"].Str);
        (ChangedFiles, Reports) = (page["changes"]["files"].Str, [.. page["changes"]["reports"].Array.Select(a => new ArtifactLine(a))]);
        IssuesPage = page["issuesPage"].IsNull ? null : new(page["issuesPage"]);
        Decisions = Full ? [.. cards.Array.Select(c => new AskCard(c)).Where(c => c.Kind == AskCard.Kinds.Decision)] : [];
    }

    /// <summary>Null before the first one, and for a chat.</summary>
    public static Delivery? Of(Json view) => view["review"].IsNull || view["deliveries"].Array is not [.., var last] all ? null
        : new(last, view["review"], view["page"], view["cards"], all.Count, view["live"].Truthy);

    public int N { get; }
    /// <summary>How many the run has made.</summary>
    public int Count { get; }
    /// <summary>The event it was recorded as.</summary>
    public int Seq { get; }
    public double At { get; }
    /// <summary>The lead's conclusion; empty when it wrote none, and its report stands for it.</summary>
    public string Headline { get; }
    public string Summary { get; }
    /// <summary>The files this round changed.</summary>
    public Many<string> Changed { get; }
    public Many<string> Suggestions { get; }
    /// <summary>Shown in full; otherwise folded to <see cref="Line"/>, which says who it waits on.</summary>
    public bool Full { get; }
    public string Line { get; }
    /// <summary>It waits on the person.</summary>
    public bool Waits { get; }
    /// <summary>The person interrupted the lead and holds it: go on, or let the turn's work stand.</summary>
    public bool Held { get; }
    /// <summary>The result is on no branch and the person decides.</summary>
    public bool MergeWaits { get; }
    public Many<string> MergeNote { get; }
    public string Asked { get; }
    public string Unresolved { get; }
    public string CritiqueNote { get; }
    public string ResultHeading { get; }
    public string DecisionsHeading { get; }
    public string ChangedFiles { get; }
    public Many<ArtifactLine> Reports { get; }
    public ArtifactLine? IssuesPage { get; }
    /// <summary>The lead's questions left with the delivery. The conversation does not draw their cards a second time.</summary>
    public Many<AskCard> Decisions { get; }
}
