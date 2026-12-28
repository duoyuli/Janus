using Janus.Base;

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
}
