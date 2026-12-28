using System.Text.RegularExpressions;

namespace Janus.SourceTests;

/// <summary>What the workflows give to GitHub's own machines, which are not ours.</summary>
public sealed partial class ReleaseTests
{
    private const string Tag = "github.event_name == 'push' && github.ref_type == 'tag'";

    private static readonly string[] Workflows = Directory.GetFiles(Path.Combine(Sources.Repository, ".github", "workflows"), "*.yml");

    private static IEnumerable<(string Workflow, string Job, string Text)> Jobs() =>
        from path in Workflows
        let text = string.Join('\n', File.ReadAllLines(path).Where(line => !line.TrimStart().StartsWith('#')))
        from job in Job().Split(text[text.IndexOf("\njobs:\n", StringComparison.Ordinal)..]).Skip(1).Chunk(2)
        select (Path.GetFileName(path), job[0], job[1]);

    private static bool Hosted(string job) => !RunsOn().Match(job).Groups[1].Value.Contains("janus-local", StringComparison.Ordinal);

    /// <summary>One secret, in one step, for a tag alone: what a branch or a run by hand starts has none to give away.</summary>
    [Fact]
    public void Machines_that_are_not_ours_are_given_one_secret_in_one_step()
    {
        var given = Assert.Single(Jobs(), job => Hosted(job.Text) && job.Text.Contains("secrets", StringComparison.Ordinal));
        Assert.Equal(("release.yml", "windows-pack"), (given.Workflow, given.Job));
        Assert.Contains($"    if: {Tag}\n", given.Text, StringComparison.Ordinal);
        Assert.Equal("secrets.JANUS_GITHUB_CLIENT_SECRET", Assert.Single(Secret().Matches(given.Text)).Value);
        Assert.Contains("secrets.", Step(given.Text, "Pack"), StringComparison.Ordinal);
        // Nor by the workflow, for all of its jobs.
        Assert.Empty(from path in Workflows let text = File.ReadAllText(path) where text[..text.IndexOf("\njobs:\n", StringComparison.Ordinal)].Contains("secrets.", StringComparison.Ordinal) select path);
    }

    /// <summary>They only read, which each job in a workflow that may write says for itself.</summary>
    [Fact]
    public void Machines_that_are_not_ours_only_read_the_repository() =>
        Assert.Empty(from job in Jobs()
                     where Hosted(job.Text) && (job.Text.Contains(": write", StringComparison.Ordinal) || job.Workflow == "release.yml" && !job.Text.Contains("permissions:\n      contents: read\n", StringComparison.Ordinal))
                     select $"{job.Workflow} {job.Job}");

    /// <summary>What people get is packed with Janus's own keys: a test's come in by `--trial`, and what they made is not what is published.</summary>
    [Fact]
    public void What_is_published_was_not_packed_for_a_test()
    {
        var jobs = Jobs().Where(j => j.Workflow == "release.yml").ToDictionary(j => j.Job, j => j.Text);
        Assert.Contains($"if: {Tag}\n", jobs["windows-pack"], StringComparison.Ordinal);
        Assert.DoesNotContain("--trial", Step(jobs["windows-pack"], "Pack"), StringComparison.Ordinal);
        Assert.Equal(["windows"], Artifact().Matches(jobs["windows-publish"]).Select(m => m.Groups[1].Value));
        Assert.Contains("name: windows, path: dist/windows,", jobs["windows-pack"], StringComparison.Ordinal);
    }

    private static string Step(string job, string name) =>
        Assert.Single(job.Split("\n      - "), step => step.StartsWith($"name: {name}\n", StringComparison.Ordinal));

    [GeneratedRegex(@"^  ([\w-]+):\n", RegexOptions.Multiline)]
    private static partial Regex Job();

    [GeneratedRegex(@"^    runs-on: (.+)$", RegexOptions.Multiline)]
    private static partial Regex RunsOn();

    [GeneratedRegex(@"secrets\S*")]
    private static partial Regex Secret();

    [GeneratedRegex(@"download-artifact@\S+\n\s+with: \{ name: ([\w-]+),")]
    private static partial Regex Artifact();
}
