using Janus.Base;
using Janus.Wire;

namespace Janus.State;

/// <summary>
/// An MCP server being written: the same server as a form or as JSON in Claude Code's `.mcp.json` shape. Taking a typed command line or JSON apart, writing the server out and the body to save it with
/// are the service's (`POST /api/library/mcp/draft`, `backend/crates/janus-library/src/mcp/view.rs`).
/// A saved server's values are never shown: what the service sent of them stays in here, a row of dots stands for each in the form's draft and in the JSON, and only the body that is saved has them again.
/// </summary>
public sealed class McpEditing : Observable
{
    public enum View { Form, Json }

    private readonly AppStore root;
    private readonly LibraryStore library;
    private readonly Json start;
    /// <summary>The saved values, by the dots that stand for them.</summary>
    private readonly Dictionary<string, string> kept = [];
    private int asked;
    private Task reading = Task.CompletedTask;

    /// <param name="from">The server as the service wrote it out, its values included.</param>
    /// <param name="item">It as the library lists it; null for a new one.</param>
    internal McpEditing(AppStore root, LibraryStore library, Json from, Json? item)
    {
        (this.root, this.library, Item) = (root, library, item);
        var vars = from["draft"]["vars"].Array.Select((v, i) =>
        {
            if (item is null || v["value"].Str.Length == 0) return v;
            // Each its own length, so one that is given another name keeps its value.
            var dots = new string('•', 8 + i);
            kept[dots] = v["value"].Str;
            return v.With("value", dots);
        });
        Draft = start = from["draft"].With("vars", Json.List(vars));
        (Line, Note) = (from["line"].Str, from["note"].Str);
    }

    public Json? Item { get; }

    /// <summary>What to fill in, said over the form: a recommended server that needs a key.</summary>
    public string Note { get; }

    /// <summary>The server as the form has it.</summary>
    public Json Draft { get; private set => Set(ref field, value); }

    /// <summary>The command line as typed, so typing a space does not get tidied away.</summary>
    public string Line { get; private set => Set(ref field, value); }

    public View Shown { get; private set => Set(ref field, value); }

    /// <summary>The JSON as typed.</summary>
    public string Text { get; private set => Set(ref field, value); } = "";

    /// <summary>Why the JSON is not one server's, while it is not.</summary>
    public string Bad { get; private set => Set(ref field, value); } = "";

    /// <summary>The servers a new server's JSON holds, when it holds more than one, by name.</summary>
    public Many<string> Several { get; private set => Set(ref field, value); } = [];

    /// <summary>Why the form did not show, once it was asked for with more than one server in the JSON; they can still be added.</summary>
    public string NoForm { get; private set => Set(ref field, value); } = "";

    public bool Dirty => Draft != start || Bad.Length > 0 || Several.Count > 0;

    public void Put(string field, Json value) => Draft = Draft.With(field, value);

    // MARK: Variables

    /// <summary>The environment (stdio) or the headers (http, sse): each its name, what was written for it now, and whether a value is saved that is not shown.</summary>
    public IReadOnlyList<(string Name, string Written, bool Kept)> Vars => [.. Draft["vars"].Array.Select(v => (v["name"].Str, kept.ContainsKey(v["value"].Str) ? "" : v["value"].Str, kept.ContainsKey(v["value"].Str)))];

    public void AddVar() => Put("vars", Json.List(Draft["vars"].Array.Append(Json.Of(("name", ""), ("value", "")))));
    public void RemoveVar(int at) => Put("vars", Json.List(Draft["vars"].Array.Where((_, i) => i != at)));
    public void NameVar(int at, string name) => ChangeVar(at, v => v.With("name", name));

    /// <summary>Another value in the place of the one saved; nothing written keeps that one.</summary>
    /// <param name="had">The dots of the one saved, when there is one.</param>
    public void WriteVar(int at, string value, string? had) => ChangeVar(at, v => v.With("value", value.Length == 0 && had is not null ? had : value));

    /// <summary>What stands for the value saved of the variable at <paramref name="at"/>; null when none is.</summary>
    public string? Dots(int at) => Draft["vars"][at]["value"].Str is var value && kept.ContainsKey(value) ? value : null;

    private void ChangeVar(int at, Func<Json, Json> change) => Put("vars", Json.List(Draft["vars"].Array.Select((v, i) => i == at ? change(v) : v)));

    // MARK: Reading what is typed

    private Task<Json> Ask(params ReadOnlySpan<(string, Json)> more)
    {
        var body = Json.Of(("draft", Draft));
        foreach (var (key, value) in more) body = body.With(key, value);
        return root.Api.Post("/api/library/mcp/draft", body);
    }

    public void TypeLine(string typed)
    {
        Line = typed;
        reading = Take(() => Ask(("line", typed)), e => Draft = Draft.With("command", e["draft"]["command"]).With("args", e["draft"]["args"]));
    }

    /// <summary>JSON that is one server goes into the form at once.</summary>
    public void TypeText(string typed)
    {
        Text = typed;
        reading = Take(() => Ask(("text", typed)), e =>
        {
            Many<string> several = [.. e["several"].Strings];
            (Bad, NoForm) = (e["error"].Str, "");
            if (Bad.Length > 0) return;
            Several = several;
            if (several.Count == 0) Draft = e["draft"];
        });
    }

    /// <summary>An answer to an older edit is dropped.</summary>
    private async Task Take(Func<Task<Json>> ask, Action<Json> take)
    {
        var mine = ++asked;
        try
        {
            var answer = await ask();
            if (mine == asked) take(answer);
        }
        catch (ApiException e)
        {
            if (mine == asked) root.Fail(e);
        }
    }

    /// <summary>Going to JSON writes the form out; back to the form needs the JSON to be one server.</summary>
    public async Task Show(View next)
    {
        await reading;
        if (next == Shown) return;
        if (next == View.Form && (Bad.Length > 0 || Several.Count > 0))
        {
            if (Bad.Length == 0) NoForm = L.Text("这里有多个服务器，表单一次只能编辑一个");
            return;
        }
        await (reading = Take(() => Ask(), e =>
        {
            if (next == View.Json) (Text, Bad) = (e["json"].Str, "");
            else Line = e["line"].Str;
            Shown = next;
        }));
    }

    // MARK: Saving

    /// <summary>Save the server, or every one the JSON holds. Whether it was taken.</summary>
    public async Task<bool> Save()
    {
        // What was typed last is part of it.
        await reading;
        if (Bad.Length > 0) return false;
        if (Several.Count > 0)
        {
            if (await root.Mutate(a => a.Post("/api/library/mcp/import", Json.Of(("text", Text))), then: library.Load) is not { } added) return false;
            var (names, skipped) = (Names(added["resources"]), string.Join(L.Text("；"), added["warnings"].Strings));
            root.Show(skipped.Length == 0 ? L.Text($"已保存 {names}") : L.Text($"已添加 {names}；跳过：{skipped}"));
            return true;
        }
        if (await root.Mutate(_ => Ask()) is not { } written) return false;
        var body = written["body"].With("vars", Json.List(written["body"]["vars"].Array.Select(v => kept.TryGetValue(v["value"].Str, out var value) ? v.With("value", value) : v)));
        var id = Draft["id"].Str;
        if (await root.Mutate(a => id.Length == 0 ? a.Post("/api/library/mcp", body) : a.Put($"/api/library/mcp/{Api.Q(id)}", body), then: library.Load) is not { } saved) return false;
        root.Show(L.Text($"已保存 {saved["name"].Str}"));
        return true;
    }

    private static string Names(Json items) => string.Join(L.Text("、"), items.Array.Select(i => i["name"].Str));
}
