using Janus.Base;
using Janus.Wire;

namespace Janus.State;

/// <summary>One row of a diff as it is read down the page. A key is its own whatever else is open, so a list keeps the rows that stay.</summary>
public abstract record DiffRow(string Key)
{
    public sealed record File(int Id, string Path, int Added, int Removed, bool Untracked, bool Open) : DiffRow($"file {Id}");
    /// <summary>Which files come next, in a chat's changes.</summary>
    public sealed record Heading(string Text, bool First) : DiffRow($"heading {Text}");
    public sealed record Hunk(int Id, string Header) : DiffRow($"hunk {Id}");
    public sealed record Line(DiffLine Of) : DiffRow($"line {Of.Id}");
    /// <summary>The box a comment on a line is written in.</summary>
    public sealed record Box(int On, bool Added) : DiffRow($"box {On}");
    /// <summary>What is written on a line; not <paramref name="Added"/>, it is still to be finished.</summary>
    public sealed record Comment(int On, string Text, bool Added) : DiffRow($"comment {On}");
    /// <summary>The server's or the app's word on a file.</summary>
    public sealed record Note(int Of, string Text) : DiffRow($"note {Of}");
    /// <summary>A file's lines are on their way.</summary>
    public sealed record Reading(int Of) : DiffRow($"reading {Of}");
}

/// <summary>The review of one diff, in the panel and in its own window alike: the files the server listed, the hunks read one file at a time since, and what the
/// person has written on it, kept while the record is open.</summary>
public sealed class DiffReview : Observable
{
    private readonly Reviews all;
    private readonly ReadOrder order = new();
    private readonly SortedDictionary<int, string> comments = [];
    private readonly Dictionary<int, string> typed = [];
    /// <summary>Files the person opened or folded; the first starts open.</summary>
    private readonly Dictionary<int, bool> opened = [];
    private readonly HashSet<int> reading = [];
    /// <summary>The first file down the page.</summary>
    private int? top;
    private int searches;
    private bool begun;

    internal DiffReview(Reviews all, Output output, DiffReview? earlier)
    {
        (this.all, Output) = (all, output);
        if (earlier is null) return;
        // What the person wrote on an earlier read of the same diff goes on.
        foreach (var (line, text) in earlier.comments) comments[line] = text;
        foreach (var (line, text) in earlier.typed) typed[line] = text;
        (Editing, summary) = (earlier.Editing, earlier.summary);
    }

    public Output Output { get; }

    /// <summary>Null until it was read, and while it is read again after a failure.</summary>
    public DiffList? List { get; private set => Set(ref field, value); }
    public Problem? Failure { get; private set => Set(ref field, value); }
    public Many<DiffRow> Rows { get; private set => Set(ref field, value); } = [];

    public string Query { get; private set => Set(ref field, value); } = "";

    /// <summary>The line being commented on.</summary>
    public int? Editing { get; private set; }

    /// <summary>What they say about the whole of it.</summary>
    public string Summary { get => summary; set => Set(ref summary, value); }
    private string summary = "";

    public int Comments => comments.Count;

    /// <summary>Whom the last comments went to, said under the files.</summary>
    public string? Sent { get; private set => Set(ref field, value); }

    /// <summary>The comments are on their way.</summary>
    public bool Sending { get; private set => Set(ref field, value); }

    /// <summary>A comment here is not sent, or not finished.</summary>
    public bool Unsent => comments.Count > 0 || typed.Count > 0;

    // MARK: Reading

    /// <summary>Read it, the first time it is shown.</summary>
    public Task Begin()
    {
        if (begun) return Task.CompletedTask;
        begun = true;
        return Load();
    }

    public Task Retry()
    {
        (Failure, List) = (null, null);
        return Load();
    }

    /// <summary>Show the files whose path holds <paramref name="query"/>.</summary>
    public async Task Search(string query)
    {
        if (query == Query) return;
        Query = query;
        var mine = ++searches;
        if (query.Length > 0) await Task.Delay(all.Pause);
        if (mine == searches) await Load();
    }

    /// <summary>The diff file by file, as the server reads it: its first files, or those the search finds.</summary>
    private async Task Load()
    {
        var n = order.Begin("list");
        try
        {
            var list = DiffList.Of(await Record.Root.Api.Get($"{At}&q={Api.Q(Query)}"));
            if (!order.Land("list", n)) return;
            if (list.Total == 0) Fail(new(L.Text("这个 diff 是空的")) { Owner = Problem.Party.User });
            else
            {
                (Failure, List) = (null, list);
                Lay();
                if (Groups is [(_, [{ Hunks: null } first, ..]), ..]) await LoadFile(first.Id);
            }
        }
        catch (ApiException e)
        {
            if (order.Land("list", n)) Fail(Problem.Of(e) with { Context = L.Text("读不了这个 diff") });
        }
    }

    private void Fail(Problem problem)
    {
        (List, Failure) = (null, problem);
        Lay();
    }

    /// <summary>One file's lines, when the list left them out.</summary>
    private async Task LoadFile(int id)
    {
        if (List?.Files.FirstOrDefault(f => f.Id == id) is not { Hunks: null } || !reading.Add(id)) return;
        try
        {
            var file = DiffFile.Of((await Record.Root.Api.Get($"{At}&file={id}"))["file"]);
            if (List is { } now) List = now with { Files = [.. now.Files.Select(f => f.Id == id ? file : f)] };
        }
        catch (ApiException)
        {
            // Folded, so that opening it again reads it again.
            opened[id] = false;
            Record.Root.Show(L.Text("读不了这个文件的改动"));
        }
        finally { reading.Remove(id); }
        Lay();
    }

    private IRecord Record => all.Record;
    private string At => $"{Record.Path}/diff?path={Api.Q(Output.Path)}";

    // MARK: The page

    public Task Turn(int file)
    {
        var open = List?.Files.FirstOrDefault(f => f.Id == file) is { } f && Open(f);
        opened[file] = !open;
        Lay();
        return open ? Task.CompletedTask : LoadFile(file);
    }

    private bool Open(DiffFile f) => opened.TryGetValue(f.Id, out var open) ? open
        : f.Id == top || Unsent && f.Hunks is { } hunks && hunks.Any(h => h.Lines.Any(l => comments.ContainsKey(l.Id) || typed.ContainsKey(l.Id)));

    /// <summary>The files as they are read down the page: a chat's in two parts, any other's in one without a heading.</summary>
    private Many<(string? Title, Many<DiffFile> Files)> Groups => List is not { Files.Count: > 0 } list ? []
        : all.Changes.OfChat ? [.. list.OfCopy(Query.Length > 0).Select(g => ((string?)g.Title, g.Files))] : [(null, list.Files)];

    private void Lay()
    {
        var rows = new List<DiffRow>();
        var groups = Groups;
        top = groups is [(_, [var first, ..]), ..] ? first.Id : null;
        foreach (var (title, files) in groups)
        {
            if (title is not null) rows.Add(new DiffRow.Heading(title, rows.Count == 0));
            foreach (var f in files) Lay(f, rows);
        }
        Rows = [.. rows];
    }

    private void Lay(DiffFile f, List<DiffRow> rows)
    {
        var open = Open(f);
        rows.Add(new DiffRow.File(f.Id, f.Path, f.Added, f.Removed, f.Untracked, open));
        if (!open) return;
        if (f.Hunks is not { } hunks)
        {
            rows.Add(new DiffRow.Reading(f.Id));
            return;
        }
        if (f.Untracked && hunks.Count == 0) rows.Add(new DiffRow.Note(f.Id, L.Text("新文件，没有可显示的文本改动；内容在工作目录里查看。")));
        foreach (var h in hunks)
        {
            rows.Add(new DiffRow.Hunk(h.Id, h.Header));
            foreach (var l in h.Lines)
            {
                rows.Add(new DiffRow.Line(l));
                if (Editing == l.Id) rows.Add(new DiffRow.Box(l.Id, comments.ContainsKey(l.Id)));
                else if (typed.TryGetValue(l.Id, out var unfinished)) rows.Add(new DiffRow.Comment(l.Id, unfinished, Added: false));
                else if (comments.TryGetValue(l.Id, out var text)) rows.Add(new DiffRow.Comment(l.Id, text, Added: true));
            }
        }
        if (f.Cut > 0) rows.Add(new DiffRow.Note(f.Id, L.Text($"还有 {f.Cut} 行没有显示，完整内容在工作目录里查看。")));
    }

    // MARK: Comments

    public void Edit(int line)
    {
        if (!all.Changes.Heard) return;
        Editing = line;
        Lay();
    }

    /// <summary>What the box on <paramref name="line"/> holds: what is typed there, else its comment.</summary>
    public string Draft(int line) => typed.GetValueOrDefault(line) ?? comments.GetValueOrDefault(line, "");

    /// <summary>Kept as it is typed: going to another line does not lose it.</summary>
    public void Type(int line, string text)
    {
        if (text == comments.GetValueOrDefault(line, "")) typed.Remove(line);
        else typed[line] = text;
        all.Wrote();
    }

    /// <summary>What is typed on <paramref name="line"/> becomes its comment; nothing typed, it has none.</summary>
    public void Add(int line)
    {
        var text = Draft(line).Trim();
        if (text.Length == 0) comments.Remove(line);
        else comments[line] = text;
        Sent = null;
        Leave(line);
    }

    public void Remove(int line)
    {
        comments.Remove(line);
        Leave(line);
    }

    /// <summary>Close the box on <paramref name="line"/>, letting go of what was typed and not added.</summary>
    public void Leave(int line)
    {
        typed.Remove(line);
        if (Editing == line) Editing = null;
        Written();
    }

    private void Written()
    {
        Lay();
        Tell(nameof(Comments));
        all.Wrote();
    }

    /// <summary>The comments as one message, written by the server in the run's language, sent to <paramref name="member"/> as any message. Once: what is written
    /// stays until it arrived.</summary>
    public async Task Send(string member)
    {
        if (Sending || comments.Count == 0) return;
        var going = comments.ToArray();
        var overall = Summary;
        Sending = true;
        try
        {
            var message = await Record.Root.Api.Post($"{Record.Path}/diff/message", Json.Of(("path", Output.Path), ("summary", overall),
                ("comments", Json.List(going.Select(c => Json.Of(("line", c.Key), ("text", c.Value)))))));
            if (!await Record.Act(Json.Of(("type", "message"), ("subtask", ""), ("member", member), ("text", message["text"].Str)))) return;
        }
        catch (ApiException e)
        {
            Record.Root.Fail(e);
            return;
        }
        finally { Sending = false; }
        // One written meanwhile did not go.
        foreach (var (line, text) in going)
            if (comments.GetValueOrDefault(line) == text) comments.Remove(line);
        if (Summary == overall) Summary = "";
        Sent = L.Text($"已发给{(member == Reviews.Lead && !all.Changes.OfChat ? L.Text("负责人") : Record.Who(member).Person.Name)}");
        // An earlier diff gives way to the newest now, and this line with it.
        if (Output.OfRun && !all.Changes.Diffs.Contains(Output)) Record.Root.Show(Sent);
        Written();
    }
}
