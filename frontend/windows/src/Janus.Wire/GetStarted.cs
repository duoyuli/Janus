using Janus.Base;

namespace Janus.Wire;

/// <summary>「开始使用 Janus」 as the server counts and words it (`getStarted` of `GET /api/sidebar`, `backend/crates/janus-holding/src/get_started.rs`): the steps to the person's first result.</summary>
public sealed class GetStarted(Json j) : Served(j)
{
    /// <summary>The page a step is taken on.</summary>
    public abstract record Go
    {
        public sealed record Agents : Go;
        public sealed record NewProject : Go;
        public sealed record Start(string Project) : Go;
        public sealed record Record(string Id, Owner Owner) : Go;

        internal static Go? Of(Json j) => j["to"].Str switch
        {
            "agents" => new Agents(),
            "newProject" => new NewProject(),
            "start" => new Start(j["project"].Str),
            "record" => new Record(j["id"].Str, Owners.Of(j["owner"].Str)),
            _ => null,
        };
    }

    public sealed class Step(Json j) : Served(j)
    {
        public string Id { get; } = j["id"].Str;
        public string Title { get; } = j["title"].Str;
        /// <summary>What it is about, or how far it is; empty once done.</summary>
        public string Note { get; } = j["note"].Str;
        public bool Done { get; } = j["done"].Truthy;
        /// <summary>The first that is not done.</summary>
        public bool Next { get; } = j["next"].Truthy;
        /// <summary>Null once done, or while an earlier step has to come first.</summary>
        public Go? To { get; } = Go.Of(j["go"]);
    }

    public string Title { get; } = j["title"].Str;
    /// <summary>How many are done, of how many.</summary>
    public string Count { get; } = j["count"].Str;
    public Many<Step> Steps { get; } = [.. j["steps"].Array.Select(s => new Step(s))];
}
