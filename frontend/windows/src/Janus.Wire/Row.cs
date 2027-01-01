using Janus.Base;

namespace Janus.Wire;

/// <summary>The space above a row: turns stand apart, the blocks of one turn sit close.</summary>
public enum Gap { None, Round, Block, Half, Line, Loose }

/// <summary>An event with the line it is told in, if it has one.</summary>
public sealed record Piece(RecordEvent Event, Line? Line);

/// <summary>One row of a conversation as it shows now (`Row`, `backend/crates/janus-view/src/turns.rs`). The server groups and words it; the
/// app applies only what the person opened and folded. Ids stay while events arrive.</summary>
public abstract record Row(int Id, Gap Gap)
{
    /// <summary>What opens a stretch of the conversation, with what Janus sent under it.</summary>
    public sealed record Section(int Id, Gap Gap, Piece Opening, Many<Piece> Injected) : Row(Id, Gap);
    /// <summary>What opened a turn, or any single event shown as itself.</summary>
    public sealed record Item(int Id, Gap Gap, Piece Piece) : Row(Id, Gap);
    /// <summary>The agent's line at the top of its turn. <paramref name="Open"/>: whether the work under it shows; null when there is none.
    /// <paramref name="Step"/>: the call a running turn is on. <paramref name="Heading"/>: what its agent last said it was thinking about, when it gave that a heading.</summary>
    public sealed record Head(int Id, Gap Gap, string Member, bool Running, double Start, string Stats, string Summary, Piece? Step, bool? Open, string? Heading = null) : Row(Id, Gap);
    /// <summary>Calls and thinking in a row. <paramref name="Open"/> null: they show under no line of their own. Opened and still without
    /// <paramref name="Calls"/>: they are on their way.</summary>
    public sealed record Activity(int Id, Gap Gap, Many<Piece> Calls, string Summary, bool? Open) : Row(Id, Gap);
    /// <summary>The <paramref name="Count"/> older rows of a turn's work that the view leaves out: <paramref name="From"/> asks for the next of them.</summary>
    public sealed record Older(int Id, Gap Gap, int Count, int From) : Row(Id, Gap);
    /// <summary>The agent's words; <paramref name="Reply"/> when they ended the turn. <paramref name="Whole"/>: whether a long one shows in full; null when
    /// it always does. <paramref name="Spoken"/>: for a reply of a turn that is over.</summary>
    public sealed record Text(int Id, Gap Gap, string Words, bool Reply, bool? Whole, Told? Spoken = null) : Row(Id, Gap);
    /// <summary>When a reply was said, in the server's words, and all of it, also where only its opening shows.</summary>
    public sealed record Told(string At, string Words);
    public sealed record Edits(int Id, Gap Gap, Many<EditedFile> Files) : Row(Id, Gap);
    /// <summary>News of the team in the lead's conversation. <paramref name="Whole"/> as for <see cref="Text"/>.</summary>
    public sealed record Post(int Id, Gap Gap, Wire.Post News, bool? Whole) : Row(Id, Gap);

    /// <summary>How a row stands under the one above it.</summary>
    /// <param name="Again">The lead goes on in its turn after someone else's news: its name is said again.</param>
    /// <param name="Named">What the lead handed out, right under the line of its own turn, which names it already.</param>
    public readonly record struct Stand(Gap Gap, bool Again, bool Named);

    /// <summary>How this row stands under <paramref name="above"/>; null at the top of the conversation.</summary>
    public Stand Under(Row? above)
    {
        var again = this is Text or Activity && above is Post { News.By: var by } && by != SessionTarget.Lead.Id;
        var named = this is Post { News: { Kind: Wire.Post.Kinds.Dispatch } news } && above is Head head && head.Member == news.By;
        // News of one line each, one after another, reads as a list.
        return new(above is null ? Gap.None : named ? Gap.Block : again ? Gap.Round : Brief(this) && Brief(above) ? Gap.Half : Gap, again, named);
    }

    /// <summary>News that shows as one line: someone began, something was done to work that is there, or a result that is not opened.</summary>
    private static bool Brief(Row row) => row is Post { News.Kind: Wire.Post.Kinds.Start } or Post { News.Act: not null } or Post { News.Submitted: not null, Whole: false } or Post { News.Found: not null, Whole: false }
        or Item { Piece.Line: Line.Act };

    /// <summary>The rows <paramref name="served"/> of <paramref name="view"/>, with what the person opened and folded by hand (<paramref name="hand"/>, by row) and when each reply was
    /// said (<paramref name="saidAt"/>, by row). One of a kind this app does not know is left out.</summary>
    public static IReadOnlyList<Row> All(Json served, RecordView view, IReadOnlyDictionary<int, bool> hand, Json? saidAt = null)
    {
        bool? Open(Json r) => r["open"].Bool is { } start ? hand.TryGetValue(r["id"].Int ?? 0, out var set) ? set : start : null;
        Many<Piece> Pieces(Json seqs) => [.. seqs.Array.Select(s => s.Int is { } seq ? view.Piece(seq) : null).OfType<Piece>()];

        var folded = served.Array.Where(r => r["kind"].Str == "head" && Open(r) == false).Select(r => r["turn"].Int).ToHashSet();
        var rows = new List<Row>();
        foreach (var r in served.Array)
        {
            if (r["fold"].Truthy && folded.Contains(r["turn"].Int)) continue;
            // Its changes are in view where the running turn made them: the card is for when it is folded.
            if (r["whileFolded"].Truthy && !folded.Contains(r["turn"].Int)) continue;
            var id = r["id"].Int ?? 0;
            var gap = r["gap"].Named(Gap.None);
            var one = r["seq"].Int is { } seq ? view.Piece(seq) : null;
            Row? row = r["kind"].Str switch
            {
                "section" when one is not null => new Section(id, gap, one, Pieces(r["injected"])),
                // Work that was deleted since has no card: it is no longer among what the chat handed out.
                "item" when one is { Line: Line.Dispatched given } && view.Dispatched.Item(given.Id) is null => null,
                "item" when one is not null => new Item(id, gap, one),
                "head" => new Head(id, gap, r["member"].Str, r["running"].Truthy, r["start"].Double ?? 0, r["stats"].Str, r["summary"].Str,
                    r["step"].Int is { } step ? view.Piece(step) : null, Open(r), r["heading"].String),
                "activity" when r["events"].Array.Count > 0 => new Activity(id, gap, Pieces(r["events"]), r["summary"].Str, Open(r)),
                "older" => new Older(id, gap, r["count"].Int ?? 0, r["from"].Int ?? 0),
                "text" when Pieces(r["events"]) is { Count: > 0 } said => Said(id, gap, said, r, Open(r), saidAt?[$"{id}"].String),
                "edits" => new Edits(id, gap, [.. r["files"].Array.Select(f => EditedFile.Of(f, view.Json["diffs"]))]),
                "post" => new Post(id, gap, new(r["post"]), Open(r)),
                _ => null,
            };
            if (row is not null) rows.Add(row);
        }
        return rows;
    }

    private static Text Said(int id, Gap gap, Many<Piece> said, Json r, bool? whole, string? at)
    {
        // Pieces keep their own whitespace, for a code block may be cut anywhere: joined as they came.
        string All() => string.Concat(said.Select(p => p.Event.Data["text"].Str)).Trim();
        var words = whole == false && r["summary"].String is { } brief ? brief : All();
        return new(id, gap, words, r["reply"].Truthy, whole, at is null ? null : new(at, whole == false ? All() : words));
    }
}
