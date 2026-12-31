using System.Text;

namespace Janus.Base;

/// <summary>What went wrong and what to do, as the server words it. The app lays it out and does what its buttons say. Only what
/// the server cannot say (it is not reachable) is worded here.</summary>
public sealed record Problem(string Title, string Fix = "", string Detail = "")
{
    /// <summary>Who can make it right: the person, time, Janus itself, or not known.</summary>
    public enum Party { Unknown, User, Wait, Janus }

    /// <summary>Where it came from: the server's words, the service not reached, or anything else the app met.</summary>
    public enum Origin { Local, Served, Unreachable }

    /// <summary>What a button of it does.</summary>
    public abstract record Target
    {
        private Target() { }
        /// <summary>A place in the app by the server's name for it, and what to show there.</summary>
        public sealed record Open(string Place, string? Item) : Target;
        /// <summary>Do again what failed, as the place it is shown knows how.</summary>
        public sealed record Retry : Target;
        /// <summary>Continue the run from where it stopped.</summary>
        public sealed record Resume : Target;
        public sealed record Link(Uri Url) : Target;

        /// <summary>Null for one this app does not know: its button is left out.</summary>
        public static Target? Of(Json j) => j["kind"].Str switch
        {
            "open" => new Open(j["place"].Str, j["item"].String),
            "retry" => new Retry(),
            "resume" => new Resume(),
            "link" when Uri.TryCreate(j["url"].Str, UriKind.Absolute, out var url) => new Link(url),
            _ => null,
        };
    }

    public sealed record Button(string Label, Target Target);

    public Party Owner { get; init; }
    public Origin From { get; init; }
    public Many<Button> Actions { get; init; } = [];
    /// <summary>What failed, as the place it is shown says it (「保存记忆失败」), above the title.</summary>
    public string? Context { get; init; }
    /// <summary>Whose logs go with it when it is reported, as the server named them; handed back as is.</summary>
    public Json Logs { get; init; } = Json.Null;

    /// <summary>A problem as the server sends it; null for anything else.</summary>
    public static Problem? Of(Json j) => j["title"].String is not { } title ? null : new(title, j["fix"].Str, j["detail"].Str)
    {
        From = Origin.Served,
        Owner = Enum.TryParse<Party>(j["owner"].Str, ignoreCase: true, out var owner) ? owner : Party.Unknown,
        Actions = [.. j["actions"].Array.Select(a => Target.Of(a["to"]) is { } to ? new Button(a["label"].Str, to) : null).OfType<Button>()],
        Context = j["context"].String,
        Logs = j["logs"],
    };

    /// <summary>The problem of any error the app met: the server's own when it sent one, else the error's words.</summary>
    public static Problem Of(Exception error) => error switch
    {
        ApiException { Problem: { } served } => served,
        ApiException { Status: 0 } => new(L.Text("连不上 Janus 服务"), L.Text("服务可能正在重启，几秒后再试。一直这样的话，退出 Janus 再打开。"), error.Message)
        {
            Owner = Party.Wait,
            From = Origin.Unreachable,
        },
        _ => new(error.Message, L.Text("看不明白原因的话，把详细信息反馈给我们。"), error.Message),
    };

    /// <summary>Whether there is anything to read past the title and the fix.</summary>
    public bool HasDetail => Detail.Length > 0 && Detail != Title;

    /// <summary>Everything shown, as text to copy.</summary>
    public string Copied => string.Join('\n', new[] { Context, Title, Fix, HasDetail ? Detail : null }.Where(s => !string.IsNullOrEmpty(s)));

    /// <summary>What 「反馈这个问题」 writes in the issue, above the version and the logs.</summary>
    public string Report
    {
        get
        {
            List<string> lines = [Context is null ? Title : L.Text($"{Context}：{Title}")];
            if (Fix.Length > 0) lines.Add(Fix);
            if (HasDetail) lines.AddRange(["", L.Text("详细信息："), Detail]);
            return string.Join('\n', lines);
        }
    }

    /// <summary>For the end-to-end state: what the page says.</summary>
    public Json Json => Json.Of(("title", Title), ("fix", Fix), ("owner", Owner.ToString().ToLowerInvariant()), ("detail", Detail), ("context", Context),
        ("actions", Json.List(Actions.Select(a => Json.Of(("label", a.Label))))));
}

/// <summary>A failed request: its status (0: the service was not reached), the server's `Problem` when it sent one, and the words
/// to show where only text goes.</summary>
public sealed class ApiException : Exception
{
    public int Status { get; }
    public Problem? Problem { get; }

    public ApiException(int status, string message, Problem? problem = null, Exception? inner = null) : base(message, inner)
    {
        Status = status;
        Problem = problem;
    }

    /// <summary>A refusal as the server sent it: the JSON error, or the body as text from anything else.</summary>
    public static ApiException Refused(int status, byte[] body)
    {
        Json said;
        try { said = Json.Parse(body); }
        catch (System.Text.Json.JsonException) { said = Json.Null; }
        var text = Encoding.UTF8.GetString(body);
        return new(status, said["message"].String ?? (text.Length == 0 ? $"HTTP {status}" : text), Problem.Of(said["error"]));
    }
}
