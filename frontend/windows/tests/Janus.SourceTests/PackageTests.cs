using System.Text.RegularExpressions;

namespace Janus.SourceTests;

/// <summary>What the installer is made of is written in more than one place.</summary>
public sealed partial class PackageTests
{
    private static readonly string Script = File.ReadAllText(Path.Combine(Sources.Windows, "scripts", "package.py"));

    /// <summary>What one app runs an agent on, the other does.</summary>
    [Fact]
    public void Both_apps_bring_the_same_node() =>
        Assert.Equal(Only(MacNode(), File.ReadAllText(Path.Combine(Sources.Repository, "frontend", "macos", "scripts", "package.sh"))), Only(Node(), Script));

    /// <summary>The library in the app reads and starts what the tool made: the two are released together.</summary>
    [Fact]
    public void The_tool_that_packs_is_of_the_librarys_version() =>
        Assert.Equal(Only(Velopack(), File.ReadAllText(Path.Combine(Sources.Windows, "Directory.Packages.props"))), Only(Vpk(), Script));

    private static string Only(Regex what, string text) => Assert.Single(what.Matches(text)).Groups[1].Value;

    [GeneratedRegex("^NODE_VERSION=\"?\\$?\\{?(?:NODE_VERSION:-)?([0-9.]+)", RegexOptions.Multiline)]
    private static partial Regex MacNode();

    [GeneratedRegex("^NODE = \\(\"([0-9.]+)\"", RegexOptions.Multiline)]
    private static partial Regex Node();

    [GeneratedRegex("Include=\"Velopack\" Version=\"([0-9.]+)\"")]
    private static partial Regex Velopack();

    [GeneratedRegex("^VPK = \\(\"([0-9.]+)\"", RegexOptions.Multiline)]
    private static partial Regex Vpk();
}
