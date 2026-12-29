using Janus.Base;

namespace Janus.Wire;

/// <summary>One event of a conversation in one line, as the server words it (`backend/crates/janus-view/src/lines.rs`). A reply has none: it is the
/// agent's own text.</summary>
public abstract record Line
{
    private Line() { }

    public sealed record Divider(string Text, Many<string> Under, Many<string> Images) : Line;
    public sealed record Attempt(string Title, string? Git, string PromptLabel) : Line;
    public sealed record Note(string Text, Tone? Tone) : Line;
    /// <summary>What Janus sent the agent.</summary>
    public sealed record Prompt(string Label, string Hint) : Line;
    /// <summary>What was said to the agent: by the person, unless it says by whom.</summary>
    public sealed record Bubbles(Many<Bubble> Items) : Line;
    public sealed record Result(string Title, Many<string> Unresolved) : Line;
    /// <summary>Something the person was asked. <paramref name="Docked"/> says it while its card is over the composer.</summary>
    public sealed record Request(string Key, bool Open, string Text, Tone? Tone, string Docked) : Line;
    /// <summary>A thought folded to how long the agent thought.</summary>
    public sealed record Thought(string Label) : Line;
    /// <summary>Digital employees the chat proposed, and what became of them. <paramref name="Number"/> is the proposal's: saving or declining names it.</summary>
    /// <param name="Created">Those made from it, and with <paramref name="Updated"/> those it changed.</param>
    public sealed record Proposal(int Number, string Title, string Status, Proposal.States State, Many<Proposal.Employee> Employees, Many<Proposal.Saved> Created, Many<Proposal.Saved> Updated) : Line
    {
        public enum States { Replaced, Open, Created, Declined }

        /// <param name="N">Its number in the proposal.</param>
        /// <param name="Change">A change to a saved one, not a new one.</param>
        public sealed record Employee(string N, string Duty, Person Person, bool Lead, bool Change);
        public sealed record Saved(string Id, string Name);

        internal static Proposal Read(Json j)
        {
            static Many<Saved> All(Json of) => [.. of.Array.Select(e => new Saved(e["id"].Str, e["name"].Str))];
            return new(j["proposal"].Int ?? 0, j["title"].Str, j["status"].Str, j["state"].Named(States.Replaced),
                [.. j["employees"].Array.Select(e => new Employee(e["n"].Str, e["duty"].Str, new("", e["name"].Str, e["hue"].Named(Hue.Grey), true, null), e["lead"].Truthy, e["change"].Truthy))],
                All(j["created"]), All(j["updated"]));
        }
    }

    /// <summary>A version of a page the agent published.</summary>
    public sealed record Artifact(ArtifactLine Page) : Line;
    /// <summary>Work the agent handed out from the chat: how it stands now is said at its card (`DispatchedWork`), not in a line at each step.</summary>
    /// <param name="Id">Its record.</param>
    public sealed record Dispatched(string Id) : Line;
    /// <summary>What such work came to. The agent reads it; the person can.</summary>
    /// <param name="Brief">What it says folded.</param>
    public sealed record HandedBack(string Id, Many<Person> People, string Who, string Title, string Brief, string Text) : Line;
    public sealed record Tool(Json Said) : Line
    {
        public enum States { Done, Waiting, Running, Failed, Cancelled }

        /// <summary>One of Janus's own tools, which <see cref="What"/> says whole.</summary>
        public bool Board { get; } = Said["board"].Truthy;
        public string Verb { get; } = Said["verb"].Str;
        public string What { get; } = Said["what"].Str;
        public bool Mono { get; } = Said["mono"].Truthy;
        public States State { get; } = Said["state"].Named(States.Done);
        /// <summary>How it ended, or that it waits, in a word.</summary>
        public Pill? Badge { get; } = Said["badge"].IsNull ? null : Pill.Of(Said["badge"]);
        /// <summary>That the agent waits for the person to allow it.</summary>
        public string Asks { get; } = Said["asks"].Str;
        /// <summary>What it touched, how long it took, what it is for and what came of it.</summary>
        public string More { get; } = string.Join(" · ", new[] { "files", "took", "about", "summary" }.Select(k => Said[k].Str).Where(s => s.Length > 0));
        /// <summary>The files it named.</summary>
        public Many<File> Files { get; } = [.. Said["open"].Array.Select(f => new File(f["path"].Str, f["name"].Str, f["line"].Int))];
        /// <summary>What the opened call leaves out.</summary>
        public Many<string> Cut { get; } = [.. Said["cut"].Strings];
        public bool Runs => State is States.Waiting or States.Running;
        /// <summary>The call in a few words: `正在运行 git log`.</summary>
        public string Words => Board ? What : string.Join(' ', new[] { Verb, What }.Where(s => s.Length > 0));

        /// <param name="Name">From the folder the work is in.</param>
        public sealed record File(string Path, string Name, int? Line)
        {
            public string Label => Line is { } line ? $"{Name}:{line}" : Name;
        }
    }

    /// <param name="Via">What became of it, or how it came: that it was taken back.</param>
    /// <param name="By">Who said it, when that was not the person.</param>
    public sealed record Bubble(string Text, Many<string> Images, string Via, HandedBy? By = null);

    /// <summary>Null for a kind this app does not know, which is left out.</summary>
    public static Line? Of(Json j)
    {
        Tone? tone = j["tone"].IsNull ? null : j["tone"].Named(Base.Tone.Gray);
        return j["kind"].Str switch
        {
            "divider" => new Divider(j["text"].Str, [.. new[] { j["sub"].String, j["git"].String }.OfType<string>()], [.. j["images"].Strings]),
            "attempt" => new Attempt(j["title"].Str, j["git"].String, j["promptLabel"].Str),
            "note" => new Note(j["text"].Str, tone),
            "prompt" => new Prompt(j["label"].Str, j["hint"].Str),
            "bubbles" => new Bubbles([.. j["items"].Array.Select(b => new Bubble(b["text"].Str, [.. b["images"].Strings], b["via"].Str, HandedBy.Of(b["by"])))]),
            "result" => new Result(j["title"].Str, [.. j["unresolved"].Strings]),
            "request" => new Request(j["key"].Str, j["open"].Truthy, j["text"].Str, tone, j["docked"].Str),
            "thought" => new Thought(j["label"].Str),
            "tool" => new Tool(j),
            "proposal" => Proposal.Read(j),
            "artifact" => new Artifact(new(j)),
            "dispatched" => new Dispatched(j["id"].Str),
            "handedBack" => new HandedBack(j["id"].Str, [.. j["people"].Array.Select(Person.Of)], j["who"].Str, j["title"].Str, j["line"].Str, j["text"].Str),
            _ => null,
        };
    }
}
