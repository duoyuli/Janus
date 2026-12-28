using System.Text.RegularExpressions;
using System.Xml.Linq;

namespace Janus.SourceTests;

/// <summary>Which project may use which (docs/architecture/20261227-windows_app.md#layers): one uses only the layers below it, never one
/// beside it. A new project gets its place here.</summary>
public sealed partial class LayerTests
{
    /// <summary>The app's layers, bottom up.</summary>
    private static readonly string[][] Layers =
    [
        ["Janus.Base"],
        ["Janus.Wire", "Janus.Platform", "Janus.Markdown"],
        ["Janus.State", "Janus.Design"],
        ["Janus.People"],
        ["Janus.Review"],
        ["Janus.Session"],
        ["Janus.Projects", "Janus.Chats", "Janus.Settings", "Janus.Employees", "Janus.Library", "Janus.Overview", "Janus.Solos", "Janus.Runs", "Janus.Steward"],
        ["Janus.Shell"],
        ["Janus.Driver"],
        ["Janus"],
    ];

    private static readonly Dictionary<string, string[]> Tests = new()
    {
        ["Janus.Tests"] = ["Janus.Base", "Janus.Wire", "Janus.Markdown", "Janus.Platform", "Janus.State"],
        ["Janus.SourceTests"] = ["Janus.Base"],
    };

    /// <summary>What <paramref name="project"/> may use; null for one with no place.</summary>
    private static HashSet<string>? Allowed(string project)
    {
        if (Tests.TryGetValue(project, out var named)) return [.. named];
        var layer = Array.FindIndex(Layers, l => l.Contains(project));
        return layer < 0 ? null : [.. Layers[..layer].SelectMany(l => l)];
    }

    private static List<(string Name, string Folder, string[] Uses)> Projects() =>
        [.. from file in Sources.Files("src", ".csproj").Concat(Sources.Files("tests", ".csproj"))
            select (Path.GetFileNameWithoutExtension(file.Name), Path.GetDirectoryName(file.Name)!,
                XDocument.Parse(file.Text).Descendants("ProjectReference").Select(r => Path.GetFileNameWithoutExtension(r.Attribute("Include")!.Value.Replace('\\', '/'))).ToArray())];

    [Fact]
    public void A_project_uses_only_the_layers_below_it()
    {
        List<string> wrong = [];
        foreach (var (name, folder, uses) in Projects())
        {
            if (Allowed(name) is not { } may)
            {
                wrong.Add($"{name}: give it a place in the table");
                continue;
            }
            wrong.AddRange(uses.Where(u => !may.Contains(u)).Select(u => $"{name} refers to {u}"));
            // A name can be written out in full, too.
            wrong.AddRange(from file in Sources.Files(folder, ".cs")
                           from line in Sources.Code(file.Text)
                           from Match used in Using().Matches(line.Text)
                           let module = used.Groups[1].Value
                           where Layers.Any(l => l.Contains(module)) && module != name && !may.Contains(module)
                           select $"{file.Name}:{line.Number} names {module}");
        }
        Assert.Empty(wrong);
    }

    [GeneratedRegex(@"^using (?:static )?(Janus\.\w+)")]
    private static partial Regex Using();

    /// <summary>What drives the app for its tests (`JANUS_SNAPSHOT_DIR`) reaches it through its seams: nothing else can name it.</summary>
    [Fact]
    public void Only_the_composition_root_links_the_driver() =>
        Assert.Equal(["Janus"], Projects().Where(p => p.Uses.Contains("Janus.Driver")).Select(p => p.Name));

    /// <summary>What decides and what is read back is in projects a Mac builds and tests, without a window.</summary>
    [Fact]
    public void What_draws_nothing_does_not_know_the_windows_controls()
    {
        string[] plain = ["Janus.Base", "Janus.Wire", "Janus.Markdown", "Janus.Platform", "Janus.State"];
        Assert.All(plain, name => Assert.All(Sources.Files($"src/{name}", ".cs"), f => Assert.DoesNotContain("Microsoft.UI", f.Text, StringComparison.Ordinal)));
        Assert.All(plain, name => Assert.All(Sources.Files($"src/{name}", ".csproj"), f => Assert.DoesNotContain("Draws.props", f.Text, StringComparison.Ordinal)));
    }

    /// <summary>Everything is in the solution, or nobody builds it.</summary>
    [Fact]
    public void The_solution_holds_every_project()
    {
        var listed = XDocument.Load(Path.Combine(Sources.Windows, "Janus.slnx")).Descendants("Project").Select(p => Path.GetFileNameWithoutExtension(p.Attribute("Path")!.Value));
        Assert.Equal(Projects().Select(p => p.Name).Order(), listed.Order());
    }
}
