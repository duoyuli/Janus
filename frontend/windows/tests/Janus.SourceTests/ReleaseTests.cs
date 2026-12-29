using System.Text.RegularExpressions;

namespace Janus.SourceTests;

/// <summary>What the workflows give to the machines they run on, most of which are not ours.</summary>
public sealed partial class ReleaseTests
{
    private const string Tag = "github.event_name == 'push' && github.ref_type == 'tag'";

    private static readonly string[] Workflows = Directory.GetFiles(Path.Combine(Sources.Repository, ".github", "workflows"), "*.yml");

    private static IEnumerable<(string Workflow, string Job, string Text)> Jobs() =>
        from path in Workflows
        let text = string.Join('\n', File.ReadAllLines(path).Where(line => !line.TrimStart().StartsWith('#')))
        from job in Job().Split(text[text.IndexOf("\njobs:\n", StringComparison.Ordinal)..]).Skip(1).Chunk(2)
        select (Path.GetFileName(path), job[0], job[1]);

    private static Dictionary<string, string> Release() => Jobs().Where(j => j.Workflow is "release.yml" or "release-windows.yml" && j.Job != "check").ToDictionary(j => j.Job, j => j.Text);

    private static bool Guarded(string job) => job.Contains("    environment: release\n", StringComparison.Ordinal);

    /// <summary>Which step of which job is given which secret. Of those that build, with other people's code, it is only what goes into the program
    /// anyway, and for a tag alone; what signs is given to the step that signs.</summary>
    [Fact]
    public void Each_secret_is_given_to_the_one_step_that_needs_it()
    {
        var given = from job in Jobs()
                    from step in job.Text.Split("\n      - ")
                    from Match secret in Secret().Matches(step)
                    select $"{job.Workflow} {job.Job} {step.Split('\n')[0]} {secret.Value}";
        Assert.Equal([
            "release-windows.yml windows-pack name: Pack secrets.JANUS_GITHUB_CLIENT_SECRET",
            "release-windows.yml windows-publish name: Sign the list of update files secrets.WINDOWS_UPDATE_KEY",
            "release.yml mac-build name: Build secrets.JANUS_GITHUB_CLIENT_SECRET",
            "release.yml mac-sign name: Sign secrets.MACOS_SIGNING_P12",
            "release.yml mac-sign name: Sign secrets.MACOS_SIGNING_PASSWORD",
        ], given.Order(StringComparer.Ordinal));
        var jobs = Release();
        Assert.Contains("\non:\n  push:\n    tags: [\"v*\"]\n\npermissions:", File.ReadAllText(Workflows.Single(path => Path.GetFileName(path) == "release-windows.yml")), StringComparison.Ordinal);
        Assert.Contains("${{ github.ref_type == 'tag' && secrets.JANUS_GITHUB_CLIENT_SECRET || '' }}", jobs["mac-build"], StringComparison.Ordinal);
        // Nor by the workflow, for all of its jobs.
        Assert.Empty(from path in Workflows let text = File.ReadAllText(path) where text[..text.IndexOf("\njobs:\n", StringComparison.Ordinal)].Contains("secrets.", StringComparison.Ordinal) select path);
    }

    /// <summary>What signs or publishes is in the environment only a tag gets into, and builds nothing: other people's code is not run beside a key.</summary>
    [Fact]
    public void What_signs_or_publishes_is_kept_apart_from_what_builds()
    {
        var jobs = Release();
        Assert.Contains("    environment: ${{ github.ref_type == 'tag' && 'release' || '' }}\n", jobs["mac-sign"], StringComparison.Ordinal);
        Assert.Equal(["mac-publish", "windows-publish"], jobs.Where(job => Guarded(job.Value)).Select(job => job.Key).Order());
        foreach (var name in new[] { "mac-sign", "mac-publish", "windows-publish" })
        {
            Assert.All(Uses().Matches(jobs[name]), use => Assert.StartsWith("actions/", use.Groups[1].Value, StringComparison.Ordinal));
            Assert.DoesNotContain("package.", jobs[name], StringComparison.Ordinal);
            Assert.DoesNotContain("cargo", jobs[name], StringComparison.Ordinal);
        }
        // Windows' go only to a release that is out, and the key is there only then.
        var windows = jobs["windows-publish"];
        Assert.InRange(windows.IndexOf("wait-for-mac", StringComparison.Ordinal), 0, windows.IndexOf("secrets.", StringComparison.Ordinal));
        Assert.Contains($"    if: {Tag}\n", jobs["mac-publish"], StringComparison.Ordinal);
    }

    /// <summary>The others only read; what queues a release again may start it.</summary>
    [Fact]
    public void Only_what_publishes_may_write()
    {
        Assert.All(Workflows, path =>
        {
            var text = File.ReadAllText(path);
            Assert.Contains("\npermissions:\n  contents: read\n", text[..text.IndexOf("\njobs:\n", StringComparison.Ordinal)], StringComparison.Ordinal);
        });
        Assert.Equal([
            "release-retry.yml retry actions: write",
            "release-windows.yml windows-publish contents: write",
            "release.yml mac-publish contents: write",
        ], (from job in Jobs() from Match write in Write().Matches(job.Text) select $"{job.Workflow} {job.Job} {write.Value.Trim()}").Order(StringComparer.Ordinal));
    }

    /// <summary>The repository is public: what gets a job onto a machine of ours runs anything there.</summary>
    [Fact]
    public void No_job_runs_on_a_machine_of_ours() =>
        Assert.All(Jobs(), job => Assert.Matches(@"^(ubuntu-24\.04|xcode-27|macos-26-intel|windows-2025)$", RunsOn().Match(job.Text).Groups[1].Value));

    /// <summary>A commit without the mark is refused before anything is packed: every job of a release comes after the one that asks for it.</summary>
    [Fact]
    public void A_release_begins_with_whether_the_commit_was_tested()
    {
        foreach (var workflow in new[] { "release.yml", "release-windows.yml" })
        {
            var jobs = Jobs().Where(job => job.Workflow == workflow).ToDictionary(job => job.Job, job => job.Text);
            Assert.Contains("release-tested.sh \"$GITHUB_SHA\"", Step(jobs["check"], "Tested"), StringComparison.Ordinal);
            Assert.DoesNotContain("continue-on-error", jobs["check"], StringComparison.Ordinal);
            Assert.All(jobs.Where(job => job.Key != "check"), job => Assert.Matches("(?m)^    needs: ", job.Value));
            Assert.All(jobs.Values, job => Assert.DoesNotMatch(@"(?m)^    if: .*(always|failure|cancelled)\(", job));
        }
    }

    /// <summary>What people get is packed with Janus's own keys: a test's come in by `--trial`, and what they made is not what is published.</summary>
    [Fact]
    public void What_is_published_was_not_packed_for_a_test()
    {
        var jobs = Release();
        Assert.DoesNotContain("--trial", Step(jobs["windows-pack"], "Pack"), StringComparison.Ordinal);
        Assert.Equal(["windows"], Artifact().Matches(jobs["windows-publish"]).Select(m => m.Groups[1].Value));
        Assert.Contains("name: windows, path: dist/windows,", jobs["windows-pack"], StringComparison.Ordinal);
    }

    /// <summary>A release is built from the commit alone. A cache is filled by other runs, and so are the files a run kept: what got into one would get into what people are given.</summary>
    [Fact]
    public void A_release_takes_nothing_from_another_run() =>
        Assert.All(Jobs().Where(job => job.Workflow.StartsWith("release", StringComparison.Ordinal)), job => Assert.DoesNotMatch(@"actions/cache|\bcache: |run-id:|run download", job.Text));

    /// <summary>What a stranger sends runs nothing here, not even after someone looked at it.</summary>
    [Fact]
    public void A_pull_request_starts_nothing() =>
        Assert.All(Workflows, path => Assert.DoesNotMatch("(?m)^[^#]*(pull_request|issue_comment)", File.ReadAllText(path)));

    private static string Step(string job, string name) =>
        Assert.Single(job.Split("\n      - "), step => step.StartsWith($"name: {name}\n", StringComparison.Ordinal));

    [GeneratedRegex(@"^  ([\w-]+):\n", RegexOptions.Multiline)]
    private static partial Regex Job();

    [GeneratedRegex(@"^    runs-on: (.+)$", RegexOptions.Multiline)]
    private static partial Regex RunsOn();

    [GeneratedRegex(@"secrets\.\w+")]
    private static partial Regex Secret();

    [GeneratedRegex(@"[\w-]+: write$", RegexOptions.Multiline)]
    private static partial Regex Write();

    [GeneratedRegex(@"\buses: (\S+)")]
    private static partial Regex Uses();

    [GeneratedRegex(@"download-artifact@\S+\n\s+with: \{ name: ([\w-]+),")]
    private static partial Regex Artifact();
}
