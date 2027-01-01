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

/// <summary>The lines an edit takes out and puts in, as a call or an approval shows them; <paramref name="Mark"/> is `+`, `-` or a space.</summary>
public sealed record CallDiff(string Path, Many<(string Mark, string Text)> Lines)
{
    public static CallDiff Of(Json j) => new(j["path"].Str, [.. j["lines"].Array.Select(l => (l["mark"].Str, l["text"].Str))]);

    /// <summary>Its path from <paramref name="folder"/>, when it is in there. The service writes both ways of a slash.</summary>
    public string In(string folder) => In(Path, folder);

    public static string In(string path, string folder)
    {
        var root = folder.TrimEnd('/', '\\');
        return root.Length > 0 && path.Length > root.Length && path[root.Length] is '/' or '\\' && path.StartsWith(root, StringComparison.OrdinalIgnoreCase) ? path[(root.Length + 1)..] : path;
    }

    /// <summary>The lines with those of one kind in a row together, each with its mark.</summary>
    public IEnumerable<(string Mark, string Text)> Blocks()
    {
        for (var i = 0; i < Lines.Count;)
        {
            var from = i;
            while (i < Lines.Count && Lines[i].Mark == Lines[from].Mark) i++;
            yield return (Lines[from].Mark, string.Join('\n', Lines.Skip(from).Take(i - from).Select(l => l.Mark + l.Text)));
        }
    }
}
