using Janus.Base;
using Janus.Wire;

namespace Janus.State;

/// <summary>The resource library's tabs: skills and MCP servers, each reached by the agents through an entry of its own.</summary>
public enum LibraryKind { Skill, Mcp }

/// <summary>The editor of a skill written in Janus.</summary>
public sealed record SkillSheet(SkillDraft Draft) : Sheet("skill");

/// <summary>A skill's SKILL.md, to read.</summary>
public sealed record SkillTextSheet(string Name, string Text) : Sheet("skill-text")
{
    /// <summary>It as Markdown to draw: the fields at its start, which are YAML, as a block of code. Read as Markdown they would be a heading.</summary>
    public string Markdown
    {
        get
        {
            var text = Text.ReplaceLineEndings("\n");
            return text.StartsWith("---\n", StringComparison.Ordinal) && text.IndexOf("\n---\n", 3, StringComparison.Ordinal) is > 0 and var end ? $"```yaml\n{text[4..Math.Max(4, end)]}\n```\n{text[(end + 5)..]}" : Text;
        }
    }
}

/// <summary>The editor of an MCP server.</summary>
public sealed record McpSheet(McpEditing Editing) : Sheet("mcp");

public sealed partial class AppStore
{
    private const string LibraryKey = "janus.libraryKind";

    /// <summary>The library tab shown. The last one opened comes back.</summary>
    public LibraryKind LibraryKind
    {
        get;
        set
        {
            if (Set(ref field, value)) Services.Defaults.Set(LibraryKey, value.ToString().ToLowerInvariant());
        }
    } = ((Json)services.Defaults.String(LibraryKey)).Named(LibraryKind.Skill);

    public void OpenLibrary(LibraryKind kind)
    {
        LibraryKind = kind;
        OpenSettings(SettingsTab.Library);
    }

    /// <summary>How often the library changed since the app opened: what shows a part of it elsewhere reads that again.</summary>
    public int LibraryChanges { get; private set => Set(ref field, value); }

    /// <summary>Show a skill's SKILL.md, to read.</summary>
    public async Task ReadSkill(string id)
    {
        if (await Skill(id) is { } skill) Show(new SkillTextSheet(skill["name"].Str, skill["content"].Str));
    }

    /// <summary>A skill with its whole SKILL.md; null when it could not be read, which is said.</summary>
    internal Task<Json?> Skill(string id) => Mutate(a => a.Get($"/api/library/resources/{Api.Q(id)}"));

    /// <summary>Prepare a server again: a command started once in its sandbox, a URL reached; its tools counted. Then <paramref name="then"/>.</summary>
    public Task WarmMcp(string id, Func<Task> then) => Mutate(a => a.Post($"/api/library/mcp/{Api.Q(id)}/warm", Json.Of([])), then: then);
}
