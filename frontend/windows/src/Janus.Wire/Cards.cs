using Janus.Base;

namespace Janus.Wire;

/// <summary>One answer the server offers on something that waits on the person, with the request it goes as.</summary>
public sealed class QuickAction(Json j) : Served(j)
{
    public string Label { get; } = j["label"].Str;
    public string Help { get; } = j["help"].Str;
    /// <summary>The answer the server suggests.</summary>
    public bool Prominent { get; } = j["prominent"].Truthy;
    /// <summary>Offered but not to be picked; <see cref="Help"/> says why.</summary>
    public bool Disabled { get; } = j["disabled"].Truthy;
    /// <summary>An approval's plain refusal.</summary>
    public bool Deny { get; } = j["deny"].Truthy;
    public Json Body { get; } = j["body"];
}

/// <summary>A request that waits on the person, worded and laid out by the server (`RequestCard`, `backend/crates/janus-view/src/cards.rs`).</summary>
public sealed class AskCard(Json j) : Served(j)
{
    public enum Kinds { Session, Question, Decision, Approval, Plan, Link, Form }

    public Kinds Kind { get; } = j["kind"].Named(Kinds.Session);
    /// <summary>What it is answered by; empty for a session's turn.</summary>
    public string Key { get; } = j["key"].Str;
    /// <summary>What it is answered by in words: `#4`; empty in an old record.</summary>
    public string Code { get; } = j["code"].Str;
    /// <summary>The event it came with: its diffs in the view go by it.</summary>
    public int Seq { get; } = j["seq"].Int ?? 0;
    public double At { get; } = j["ts"].Double ?? 0;
    public Pill Pill { get; } = Pill.Of(j["pill"]);
    /// <summary>Who asks, a member's id.</summary>
    public string Member { get; } = j["member"].Str;
    public string Title { get; } = j["title"].Str;
    public string Text { get; } = j["text"].Str;
    /// <summary>To read before answering: an approval holds characters that do not show.</summary>
    public string Warning { get; } = j["warning"].Str;
    public string Reason { get; } = j["reason"].Str;
    public string Command { get; } = j["command"].Str;
    public string Url { get; } = j["url"].Str;
    public Many<(string Label, string Value)> Facts { get; } = [.. j["facts"].Array.Select(f => (f[0].Str, f[1].Str))];
    public Many<string> Options { get; } = [.. j["options"].Strings];
    public string Recommend { get; } = j["recommend"].Str;
    public Many<QuickAction> Actions { get; } = [.. j["actions"].Array.Select(a => new QuickAction(a))];
    public string Impact { get; } = j["impact"].Str;
    public string Always { get; } = j["always"].Str;
    public Many<AskField> Fields { get; } = [.. j["fields"].Array.Select(f => new AskField(f))];
    public string Footnote { get; } = j["footnote"].Str;
    /// <summary>The conversation a session's card opens.</summary>
    public SessionTarget? Session { get; } = SessionTarget.Of(j["session"].Str);
    /// <summary>None for an approval, whose <see cref="Actions"/> carry their bodies; a plan's sends what to change in it.</summary>
    public AskReply? Reply { get; } = j["reply"].IsNull ? null : new(j["reply"]);
    /// <summary>The work it comes from, in the chat that handed that out: it is answered there. Null for a request of the record that shows it.</summary>
    public AskOrigin? Of { get; } = j["of"].IsNull ? null : new(j["of"]);
    /// <summary>The edits it asks about, where they come with it: those of a request of the record itself are in its view (`RecordView.Diffs`).</summary>
    public Many<CallDiff> Diffs { get; } = [.. j["diffs"].Array.Select(CallDiff.Of)];
    /// <summary>It can be answered now, as the server says.</summary>
    public bool Answerable { get; } = j["answerable"].Truthy;

    /// <summary>The words the person wrote on it: <paramref name="note"/>, then each text of <paramref name="form"/> under its field's name. What is only picked can be
    /// picked again.</summary>
    public string Written(string note, IReadOnlyDictionary<string, Json> form)
    {
        List<string> lines = [note.Trim()];
        foreach (var field in Fields)
        {
            var key = field.Kind is AskField.Kinds.Line or AskField.Kinds.Text ? field.Key : field.Custom?.Key;
            if (key is not null && form.GetValueOrDefault(key)?.String?.Trim() is { Length: > 0 } text) lines.Add(L.Text($"{field.Title}：{text}"));
        }
        return string.Join('\n', lines.Where(l => l.Length > 0));
    }
}

/// <summary>One field of a form, as the server read it from its schema.</summary>
public sealed class AskField(Json j) : Served(j)
{
    public enum Kinds { Text, Line, Number, Bool, Choice, Multi }

    public sealed record Choice(Json Value, string Label, string About);

    public string Key { get; } = j["key"].Str;
    public string Title { get; } = j["title"].Str;
    public string Description { get; } = j["description"].Str;
    public bool Required { get; } = j["required"].Truthy;
    public Kinds Kind { get; } = j["kind"].Named(Kinds.Text);
    public Many<Choice> Choices { get; } = [.. j["choices"].Array.Select(c => new Choice(c["value"], c["label"].Str, c["desc"].Str))];
    /// <summary>The field for the person's own answer beside the choices, and its placeholder.</summary>
    public (string Key, string Placeholder)? Custom { get; } = j["custom"] is { IsNull: false } c ? (c["key"].Str, c["placeholder"].Str) : null;
}

/// <summary>How an answer is sent, as the server lays it out: the body with the values still empty, the field each value goes into and what has to be filled
/// first. The app puts the values where it says; the rules are the server's.</summary>
public sealed class AskReply(Json j) : Served(j)
{
    private readonly string pick = j["pick"].Str, text = j["text"].Str, free = j["free"].Str, form = j["form"].Str;
    private readonly Many<(Many<string> At, string Title)> needs = [.. j["needs"].Array.Select(n => (new Many<string>([.. n["at"].Strings]), n["title"].Str))];

    public Json Body { get; } = j["body"];

    /// <summary>The body with the person's values in it, and the titles of what is still missing.</summary>
    public (Json Body, IReadOnlyList<string> Missing) Fill(string picked, string written, IReadOnlyDictionary<string, Json> values)
    {
        var body = Body;
        if (pick.Length > 0 && picked.Length > 0) body = body.With(pick, picked);
        // Without an option picked, what is written may be the answer itself rather than a note to one.
        if (text.Length > 0) body = body.With(picked.Length == 0 && free.Length > 0 ? free : text, written.Trim());
        if (form.Length > 0) body = body.With(form, Json.Map(values.Where(v => !Blank(v.Value))));
        return (body, [.. needs.Where(n => Blank(n.At.Aggregate(body, (at, key) => at[key]))).Select(n => n.Title)]);
    }

    private static readonly Json Nothing = Json.List([]);

    private static bool Blank(Json v) => v.IsNull || v.String is "" || v == Nothing;
}

/// <summary>A command, the end of what it wrote, and what that leaves out in the server's words, empty for nothing (`backend/crates/janus-view/src/output.rs`).</summary>
public sealed record OutputTail(string Command, string Text, string Cut)
{
    public static OutputTail? Of(Json j) => j.IsNull ? null : new(j["command"].Str, j["text"].Str, j["cut"].Str);
}

/// <summary>The lines an edit takes out and puts in, as a call or an approval shows them. <paramref name="Rest"/>: how many changed lines come after the last of them.</summary>
public sealed record CallDiff(string Path, int Added, int Removed, Many<CallDiff.Line> Lines, int Rest = 0)
{
    /// <param name="Mark">`+`, `-` or a space.</param>
    /// <param name="Number">Its number in the file, a removed line's the one it had; null where nobody said.</param>
    public readonly record struct Line(string Mark, string Text, int? Number = null);

    public static CallDiff Of(Json j) => new(j["path"].Str, j["added"].Int ?? 0, j["removed"].Int ?? 0, [.. j["lines"].Array.Select(l => new Line(l["mark"].Str, l["text"].Str, l["line"].Int))], j["rest"].Int ?? 0);

    /// <summary>Its path from <paramref name="folder"/>, when it is in there. The service writes both ways of a slash.</summary>
    public string In(string folder) => In(Path, folder);

    public static string In(string path, string folder)
    {
        var root = folder.TrimEnd('/', '\\');
        return root.Length > 0 && path.Length > root.Length && path[root.Length] is '/' or '\\' && path.StartsWith(root, StringComparison.OrdinalIgnoreCase) ? path[(root.Length + 1)..] : path;
    }

    /// <summary>The lines in view at first, over all the changes of a call, and about how many characters of one.</summary>
    public const int Shown = 16, Chars = 240;

    /// <summary>The beginning of <paramref name="diffs"/>, each line with what of it is in view.</summary>
    public static Many<CallDiff> Beginning(IReadOnlyList<CallDiff> diffs)
    {
        var (left, some) = (Shown, new List<CallDiff>());
        foreach (var diff in diffs.TakeWhile(_ => left > 0))
        {
            some.Add(diff with { Lines = [.. diff.Lines.Take(left).Select(l => l.Text.Length > Chars ? l with { Text = l.Text[..(char.IsHighSurrogate(l.Text[Chars - 1]) ? Chars - 1 : Chars)] + "…" } : l)] });
            left -= diff.Lines.Count;
        }
        return [.. some];
    }

    /// <summary>Whether <see cref="Beginning"/> leaves anything out.</summary>
    public static bool Cuts(IReadOnlyList<CallDiff> diffs) => diffs.Sum(d => d.Lines.Count) > Shown || diffs.Any(d => d.Lines.Any(l => l.Text.Length > Chars));

    /// <summary>How many characters the numbers take, those and the space after them; 0 without any.</summary>
    public int Gutter => Math.Max(Least, Lines.Max(l => l.Number) is { } most ? $"{most}".Length + 2 : 0);

    /// <summary>How many they take at least (<see cref="Aligned"/>).</summary>
    public int Least { get; init; }

    /// <summary><paramref name="diffs"/> with their lines standing under each other's.</summary>
    public static Many<CallDiff> Aligned(IReadOnlyList<CallDiff> diffs) => [.. diffs.Select(d => d with { Least = diffs.Max(x => x.Gutter) })];

    /// <summary>The lines with those of one kind in a row together, each with its number and its mark, and where in the text the code of each starts.</summary>
    public IEnumerable<(string Mark, string Text, Many<int> Code)> Blocks()
    {
        var gutter = Gutter;
        for (var i = 0; i < Lines.Count;)
        {
            var from = i;
            while (i < Lines.Count && Lines[i].Mark == Lines[from].Mark) i++;
            var (text, code) = (new System.Text.StringBuilder(), new List<int>());
            foreach (var l in Lines.Skip(from).Take(i - from))
            {
                if (code.Count > 0) text.Append('\n');
                if (gutter > 0) text.Append($"{l.Number}".PadLeft(gutter - 2)).Append("  ");
                code.Add(text.Append(l.Mark).Length);
                text.Append(l.Text);
            }
            yield return (Lines[from].Mark, text.ToString(), [.. code]);
        }
    }
}
