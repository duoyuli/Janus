using Janus.Base;

namespace Janus.Wire;

/// <summary>What was done with the collaboration tools, as the server words it (`docs/interfaces/20261230-collaboration_views.md`): a chat, a task and the
/// steward's conversation are sent the same shapes.</summary>
public static class Shown
{
    /// <summary>What a name in a line opens: another record, or a subtask or an issue of the one that shows it.</summary>
    public abstract record Place
    {
        private Place() { }

        public sealed record Record(string Id, Owner Owner) : Place, IElsewhere;
        public sealed record Subtask(string Id) : Place;
        public sealed record Issue(string Id) : Place;

        /// <summary>Null for nothing to open, or a kind this app does not know: the words stay.</summary>
        public static Place? Of(Json j) => j["id"].Str is not { Length: > 0 } id ? null : j["kind"].Str switch
        {
            "record" => new Record(id, Owners.Of(j["owner"].Str)),
            "subtask" => new Subtask(id),
            "issue" => new Issue(id),
            _ => null,
        };
    }

    /// <summary>A part of a line. The parts follow one another as they are, with nothing between them.</summary>
    public sealed record Span(string Text, Place? Open)
    {
        public static Many<Span> All(Json j) => [.. j.Array.Select(s => new Span(s["text"].Str, Place.Of(s["open"])))];

        /// <summary>The whole line, for assistive technology.</summary>
        public static string Words(IEnumerable<Span> spans) => string.Concat(spans.Select(s => s.Text));
    }

    /// <summary>What an agent did with one of Janus's tools, in a line.</summary>
    /// <param name="Icon">By the server's name for it (`Marks`).</param>
    /// <param name="Said">How the words that went with it begin, in one line.</param>
    /// <param name="Tail">What came of it.</param>
    /// <param name="Loud">The person should look at it.</param>
    /// <param name="Body">What it opens to; null for a line that says everything.</param>
    public sealed record Act(string Icon, Many<Span> Spans, string Said, string Tail, bool Loud, Act.Under? Body)
    {
        public abstract record Under
        {
            private Under() { }

            public sealed record Text(string Words) : Under;
            /// <summary>What it was and what it is now, each with its name.</summary>
            public sealed record Change(Many<(string Label, string Text)> Parts) : Under;
            /// <summary>Work it left going, each to be stopped by itself. It shows without being opened.</summary>
            public sealed record Work(string Title, Many<Dispatched> Items) : Under;

            public static Under? Of(Json j) => j["kind"].Str switch
            {
                "text" => new Text(j["text"].Str),
                "change" => new Change([.. j["parts"].Array.Select(p => (p["label"].Str, p["text"].Str))]),
                "work" => new Work(j["title"].Str, [.. j["items"].Array.Select(i => new Dispatched(i))]),
                _ => null,
            };
        }

        /// <summary>The line in words.</summary>
        public string Words => Span.Words(Spans) + Said + (Tail.Length > 0 ? " · " + Tail : "");

        public static Act Of(Json j) => new(j["icon"].Str, Span.All(j["spans"]), j["said"].Str, j["tail"].Str, j["tone"].Named(Tone.Gray) is Tone.Amber or Tone.Red, Under.Of(j["body"]));
    }

    /// <summary>Something that was asked: who asks whom, what, and how it was answered.</summary>
    public sealed class Asked(Json j) : Served(j)
    {
        /// <summary>The card it is answered on, by its key there.</summary>
        public string Key { get; } = j["key"].Str;
        /// <summary>What it is answered by in words: `#4`. None in an old record.</summary>
        public string Code { get; } = j["code"].Str;
        /// <summary>Who asks, a member's id.</summary>
        public string By { get; } = j["by"].Str;
        /// <summary>Their face, where that page is not one of theirs: the steward's.</summary>
        public Person? Face { get; } = j["face"].IsNull ? null : Person.Of(j["face"]);
        public string Line { get; } = j["line"].Str;
        /// <summary>The record it comes from, where that is another.</summary>
        public Many<Span> From { get; } = Span.All(j["from"]);
        public string Text { get; } = j["text"].Str;
        /// <summary>It is a plan, which the words have whole; they are empty when the agent's reply right above it says it.</summary>
        public bool Plan { get; } = j["plan"].Truthy;
        /// <summary>The words are Markdown. An approval's are not: they name a step, a command or a path as it is written.</summary>
        public bool Markdown { get; } = j["markdown"].Truthy;
        /// <summary>What an approval lets run, to the letter.</summary>
        public string Command { get; } = j["command"].Str;
        public Many<string> Options { get; } = [.. j["options"].Strings];
        public string Recommend { get; } = j["recommend"].Str;
        public string Why { get; } = j["why"].Str;
        /// <summary>Whom it was put to before, and why it came to the person.</summary>
        public string Came { get; } = j["came"].Str;
        public Pill State { get; } = Pill.Of(j["state"]);
        /// <summary>Who answered, and what.</summary>
        public string Answer { get; } = j["answer"].Str;
        public string Note { get; } = j["note"].Str;
        /// <summary>It waits on the person now.</summary>
        public bool You { get; } = j["you"].Truthy;

        /// <summary>The one of <paramref name="cards"/> it is answered on, while it waits on the person.</summary>
        public AskCard? Card(IEnumerable<AskCard> cards) => You ? About(cards) : null;

        /// <summary>The one of <paramref name="cards"/> about it: a card of another record's request is named after that record.</summary>
        public AskCard? About(IEnumerable<AskCard> cards)
        {
            if (Key.Length == 0) return null;
            var record = From.Select(s => s.Open).OfType<Place.Record>().FirstOrDefault()?.Id;
            return cards.FirstOrDefault(c => record is not null ? c.Key == $"{record}/{Key}" : c.Key == Key || c.Of is { } of && c.Key == $"{of.Id}/{Key}");
        }

        public static Asked? Read(Json j) => j.IsNull ? null : new(j);
    }

    /// <summary>What someone handed in.</summary>
    /// <param name="Again">Which time, once more than one.</param>
    /// <param name="Gaps">What is still missing, in their words.</param>
    /// <param name="Unchanged">The issues they left as they are.</param>
    public sealed record Submitted(string Title, string Again, string Text, Many<string> Gaps, string Unchanged)
    {
        public static Submitted? Of(Json j) => j.IsNull ? null : new(j["title"].Str, j["again"].Str, j["text"].Str, [.. j["gaps"].Strings], j["unchanged"].Str);

        /// <summary>There is something to open.</summary>
        public bool More => Text.Length > 0 || Gaps.Count > 0 || Unchanged.Length > 0;
    }

    /// <summary>What someone who looked over the work found. An issue without an id is not on the task's list yet.</summary>
    /// <param name="Still">Those of before that are still there.</param>
    /// <param name="Resolved">Those of before that are settled now.</param>
    public sealed record Found(string Title, bool Loud, Many<SubtaskPage.Issue> Issues, string Still, string Resolved)
    {
        public static Found? Of(Json j) => j.IsNull ? null : new(j["title"].Str, j["tone"].Named(Tone.Gray) is Tone.Amber or Tone.Red, [.. j["issues"].Array.Select(SubtaskPage.Issue.Of)], j["still"].Str, j["resolved"].Str);
    }

    /// <summary>Work brought to a branch: by whom and where to, whose it is, why, and how it is taken back.</summary>
    /// <param name="Undo">The command that takes it back; empty where there is none.</param>
    public sealed record Brought(string Title, string Files, Many<Span> Work, string Why, string UndoLine, string Undo)
    {
        public static Brought? Of(Json j) => j.IsNull ? null : new(j["title"].Str, j["files"].Str, Span.All(j["work"]), j["why"].Str, j["undoLine"].Str, j["undo"].Str);
    }
}
