using System.Net;
using System.Security.Cryptography;
using System.Text;
using Janus.Base;
using Janus.Platform;
using Janus.State;
using Velopack.Locators;

namespace Janus.Tests;

public sealed class UpdaterTests
{
    private const string Now = "2026.12.07.3";

    [Theory]
    [InlineData("2026.12.07.3", "2026.1207.3")]
    [InlineData("2026.01.07", "2026.107.0")]
    [InlineData("2026.12.22.10-rc.2", "2026.1222.10-rc.2")]
    [InlineData("0", null)]
    [InlineData("2026.12.07.3-beta", null)]
    [InlineData("2026.12.07.3/../x", null)]
    public void A_version_has_the_form_the_packages_take(string version, string? packed) => Assert.Equal(packed, Versions.OfPackage(version));

    [Fact]
    public void Versions_are_in_the_order_they_came()
    {
        string[] inOrder = ["2026.11.30.9", "2026.12.01", "2026.12.01.2-rc.1", "2026.12.01.2-rc.10", "2026.12.01.2", "2026.12.01.10", "2027.01.01"];
        for (var i = 0; i < inOrder.Length; i++)
            for (var j = 0; j < inOrder.Length; j++)
                Assert.Equal(i > j, Versions.IsNewer(inOrder[i], inOrder[j]));
    }

    [Fact]
    public void Each_channel_finds_its_own_and_nothing_older() => OneThread.Run(async () =>
    {
        using var github = new GitHub();
        github.Publish("2026.12.08");
        github.Publish("2026.12.09-rc.1");
        github.Publish("2026.12.09-rc.2");
        Assert.Equal("2026.12.08", (await github.Releases.Find(Channel.Stable, Now, TestContext.Current.CancellationToken)).Release?.Version);
        Assert.Equal("2026.12.09-rc.2", (await github.Releases.Find(Channel.Rc, Now, TestContext.Current.CancellationToken)).Release?.Version);
        // The candidate became a release: RC is only told of it.
        github.Publish("2026.12.09");
        Assert.Equal((null, "2026.12.09"), await github.Releases.Find(Channel.Rc, "2026.12.09-rc.2", TestContext.Current.CancellationToken));
        Assert.Equal((null, null), await github.Releases.Find(Channel.Stable, "2026.12.10", TestContext.Current.CancellationToken));
    });

    [Fact]
    public void A_release_without_files_for_windows_is_passed_over() => OneThread.Run(async () =>
    {
        using var github = new GitHub();
        github.Publish("2026.12.08", windows: false);
        Assert.Equal((null, null), await github.Releases.Find(Channel.Stable, Now, TestContext.Current.CancellationToken));
        github.Publish("2026.12.09-rc.1");
        github.Publish("2026.12.09-rc.2", windows: false);
        Assert.Equal("2026.12.09-rc.1", (await github.Releases.Find(Channel.Rc, Now, TestContext.Current.CancellationToken)).Release?.Version);
    });

    /// <summary>The list is away for a moment while a platform's part is added to it: that is no failure.</summary>
    [Fact]
    public void A_release_whose_list_is_away_for_a_moment_is_no_update_yet() => OneThread.Run(async () =>
    {
        using var github = new GitHub();
        github.Publish("2026.12.08");
        var list = github.Files["/2026.12.08.json"];
        github.Files.Remove("/2026.12.08.json");
        var updater = github.Updater(Now, new(), new Installer());
        await updater.Check();
        Assert.IsType<Updater.Phase.UpToDate>(updater.Now);
        // In one line, when it was looked for too; a stable app on stable needs no word on its channel.
        Assert.Matches("^已是最新，.+ 检查过$", updater.Status.Title);
        Assert.Equal(("", false, ""), (updater.Status.Note, updater.Status.News, updater.ChannelNote));
        github.Files["/2026.12.08.json"] = list;
        await updater.Check();
        Assert.Equal(("2026.12.08", true), (updater.Latest?.Version, updater.Status.News));
    });

    private static readonly string[] Kinds = ["full", "delta"];

    /// <summary>What a list says of the files, as scripts/package.py writes it.</summary>
    [Fact]
    public void A_difference_is_from_the_release_it_names()
    {
        var urls = new Dictionary<string, Uri>();
        foreach (var kind in Kinds) { urls[$"Janus-a-{kind}.nupkg"] = new Uri($"https://files.test/Janus-a-{kind}.nupkg"); }
        UpdateRelease? Read(string minimum, string from) => Releases.Release("2026.12.29", Json.Parse($$"""
            {"platform":"windows","version":"2026.12.29","minimumSystemVersion":"{{minimum}}","files":[{"kind":"installer","name":"Janus-Installer-Windows-2026.12.29.exe"},
            {"kind":"delta","name":"Janus-a-delta.nupkg","size":1,"sha256":"{{new string('a', 64)}}","from":"{{from}}"},{"kind":"full","name":"Janus-a-full.nupkg","size":2,"sha256":"{{new string('b', 64)}}"}]}
            """), urls, "", null);
        Assert.Equal(("Janus-a-full.nupkg", "2026.1228.1", null), (Read("10.0.22000", "2026.12.28.1")!.Full.Name, Read("10.0.22000", "2026.12.28.1")!.Difference?.From, Read("10.0.22000", "2026.12.28.1")!.Full.From));
        Assert.Null(Read("99.0", "2026.12.28.1"));
        Assert.Throws<UpdateException>(() => Read("10.0.22000", "the one before"));
    }

    [Theory]
    [InlineData("name", "..\\\\Janus-x.nupkg")]
    [InlineData("name", "Janus-elsewhere.nupkg")]
    [InlineData("sha256", "")]
    [InlineData("version", "2026.12.07.3")]
    [InlineData("platform", "mac")]
    [InlineData("minimumSystemVersion", "")]
    public void A_manifest_that_says_something_else_is_refused(string field, string value) => OneThread.Run(async () =>
    {
        using var github = new GitHub();
        github.Publish("2026.12.08", change: (field, value));
        var e = await Assert.ThrowsAsync<UpdateException>(() => github.Releases.Find(Channel.Stable, Now, TestContext.Current.CancellationToken));
        Assert.Equal("发布里的更新清单不完整", e.Message);
    });

    /// <summary>What somebody who can change a release, and has not the key, can make of it.</summary>
    [Theory]
    [InlineData("unsigned")]
    [InlineData("empty")]
    [InlineData("not a signature")]
    [InlineData("no base64")]
    [InlineData("cut short")]
    [InlineData("something after")]
    [InlineData("zeros")]
    [InlineData("numbers too long")]
    [InlineData("a stranger's")]
    [InlineData("changed after")]
    [InlineData("another's")]
    public void A_release_janus_did_not_sign_is_not_taken(string how) => OneThread.Run(async () =>
    {
        using var github = new GitHub();
        using var stranger = ECDsa.Create(ECCurve.NamedCurves.nistP256);
        github.Publish("2026.12.08");
        const string list = "/2026.12.08.json";
        var (said, signed) = github.Part(list);
        void Signed(byte[] by) => github.Files[list] = GitHub.List(said, Convert.ToBase64String(by));
        switch (how)
        {
            case "unsigned": github.Files[list] = GitHub.List(said, null); break;
            case "empty": Signed([]); break;
            case "no base64": github.Files[list] = GitHub.List(said, "signed, honestly"); break;
            case "not a signature": Signed("signed, honestly"u8.ToArray()); break;
            case "cut short": Signed(signed[..^10]); break;
            case "something after": Signed([.. signed, 0]); break;
            // The form of a signature, and numbers no key makes.
            case "zeros": Signed([0x30, 6, 2, 1, 0, 2, 1, 0]); break;
            case "numbers too long": Signed([0x30, 84, 2, 40, .. Enumerable.Repeat((byte)0x7f, 40), 2, 40, .. Enumerable.Repeat((byte)0x7f, 40)]); break;
            case "a stranger's": Signed(GitHub.Sign(stranger, Encoding.UTF8.GetBytes(said))); break;
            // One space more says the same, and is not what was signed.
            case "changed after": github.Files[list] = GitHub.List(said + " ", Convert.ToBase64String(signed)); break;
            case "another's":
                github.Publish("2026.12.09-rc.1");
                Signed(github.Part("/2026.12.09-rc.1.json").Signature);
                break;
        }
        var installer = new Installer();
        var updater = github.Updater(Now, new(), installer);
        updater.IsBusy = () => Task.FromResult(false);
        await updater.Check();
        Assert.Equal(("没能检查更新", "新版本没有 Janus 的签名，或者签名不对，没有更新"), (updater.Status.Title, updater.Status.Problem?.Title));
        // Nor is the person sent to install it by hand.
        Assert.Empty(updater.Status.Problem!.Actions);
        Assert.Null(updater.Latest);
        Assert.Null(installer.Replaced);
    });

    /// <summary>The old list and its signature are ours; under a new tag they would bring an old version back.</summary>
    [Fact]
    public void What_was_signed_for_one_version_is_not_taken_for_another() => OneThread.Run(async () =>
    {
        using var github = new GitHub();
        github.Publish("2026.12.07.2");
        github.Publish("2026.12.08");
        github.Files["/2026.12.08.json"] = github.Files["/2026.12.07.2.json"];
        var e = await Assert.ThrowsAsync<UpdateException>(() => github.Releases.Find(Channel.Stable, Now, TestContext.Current.CancellationToken));
        Assert.Equal("发布里的更新清单不完整", e.Message);
    });

    [Fact]
    public void The_spare_key_signs_as_well() => OneThread.Run(async () =>
    {
        using var github = new GitHub { SignsWithSpare = true };
        github.Publish("2026.12.08");
        Assert.Equal("2026.12.08", (await github.Releases.Find(Channel.Stable, Now, TestContext.Current.CancellationToken)).Release?.Version);
    });

    [Fact]
    public void Only_a_key_of_the_kind_used_is_one()
    {
        using var other = ECDsa.Create(ECCurve.NamedCurves.nistP384);
        Assert.Throws<CryptographicException>(() => new UpdateKeys(GitHub.Public(other)));
        Assert.ThrowsAny<Exception>(() => new UpdateKeys("bm90IGEga2V5"));
        Assert.False(new UpdateKeys().Signed([1], [1]));
    }

    /// <summary>What scripts/update_signing.py signs with openssl, .NET reads.</summary>
    [Fact]
    public void A_signature_made_by_openssl_is_read() =>
        Assert.True(new UpdateKeys("MFkwEwYHKoZIzj0CAQYIKoZIzj0DAQcDQgAE/V6ESnRsE6v8Xr6qfh0fdVDdZlsnBZTwtcGltS2OieNg2PVvSL0x9spYyh1lFZqOZx1M6hdRtqoZ/kEArqFxtw==")
            .Signed("janus"u8.ToArray(), Convert.FromBase64String("MEUCIQCgHWfSHxLNV+N/P0RKBI8j9o9ABRO+WzBR4pBSKIiYcAIgTkdaAVOvIa81Q3SRanOpDH/KvUNG2G3SSWRXalBiJLc=")));

    [Fact]
    public void A_new_version_is_brought_and_installed_once_nothing_is_at_work() => OneThread.Run(async () =>
    {
        using var github = new GitHub();
        github.Publish("2026.12.08");
        var (installer, left, busy) = (new Installer(), 0, true);
        var updater = github.Updater(Now, new(), installer);
        updater.IsBusy = () => Task.FromResult(busy);
        updater.Leave = () => left++;
        await updater.Check();
        Assert.IsType<Updater.Phase.Ready>(updater.Now);
        Assert.Equal((UpdateAction.Restart, "2026.12.08 已下载"), (updater.Status.Action, updater.Status.Title));
        await Task.Delay(100, TestContext.Current.CancellationToken);
        Assert.Null(installer.Replaced);
        busy = false;
        updater.RunNews();
        await OneThread.Until(() => left == 1, "the app to end");
        Assert.Equal("2026.12.08", installer.Replaced);
        Assert.True(updater.Status.Busy);
    });

    [Fact]
    public void With_automatic_updates_off_the_person_says_when() => OneThread.Run(async () =>
    {
        using var github = new GitHub();
        github.Publish("2026.12.08");
        var (installer, defaults) = (new Installer(), new Defaults());
        var updater = github.Updater(Now, defaults, installer);
        updater.IsBusy = () => Task.FromResult(false);
        updater.Automatic = false;
        await updater.Check();
        Assert.Equal(UpdateAction.Download, updater.Status.Action);
        await updater.Download();
        await Task.Delay(100, TestContext.Current.CancellationToken);
        Assert.Null(installer.Replaced);
        updater.Install();
        Assert.Equal("2026.12.08", installer.Replaced);
        Assert.False(github.Updater(Now, defaults, installer).Automatic);
    });

    [Fact]
    public void One_that_could_not_be_put_in_place_says_so_and_is_not_tried_again_by_itself() => OneThread.Run(async () =>
    {
        using var github = new GitHub();
        github.Publish("2026.12.08");
        var (installer, defaults) = (new Installer(), new Defaults());
        var before = github.Updater(Now, defaults, installer);
        await before.Check();
        before.Install();
        // The old version opens again.
        (installer, var after) = (new(), github.Updater(Now, defaults, new Installer()));
        after.IsBusy = () => Task.FromResult(false);
        Assert.Equal("没能更新到 2026.12.08", after.Status.Title);
        OpensPage(after);
        await after.Check();
        OpensPage(after);
        Assert.Equal(("没能更新到 2026.12.08", UpdateAction.Retry), (after.Status.Title, after.Status.Action));
        await after.Retry();
        Assert.IsType<Updater.Phase.Ready>(after.Now);
        // The new one says nothing of it.
        defaults.Set("janus.updatingTo", Json.Of(("version", "2026.12.08"), ("page", "https://github.test/2026.12.08")));
        Assert.IsType<Updater.Phase.Idle>(github.Updater("2026.12.08", defaults, installer).Now);

        // What it says to do by hand has its button.
        static void OpensPage(Updater updater) =>
            Assert.Equal(new Problem.Button("打开发布页", new Problem.Target.Link(new("https://github.test/2026.12.08"))), Assert.Single(updater.Status.Problem!.Actions));
    });

    [Fact]
    public void Changing_the_channel_drops_what_the_other_one_had() => OneThread.Run(async () =>
    {
        using var github = new GitHub();
        github.Publish("2026.12.08");
        var updater = github.Updater(Now, new(), new Installer());
        await updater.Check();
        updater.Following = Channel.Rc;
        await OneThread.Until(() => updater.Now is Updater.Phase.UpToDate, "the look on the other channel");
        Assert.Null(updater.Latest);
        Assert.Equal("2026.12.08", updater.NewerStable);
        Assert.Contains("稳定版已经有 2026.12.08", updater.ChannelNote, StringComparison.Ordinal);
        updater.Install();
        Assert.IsType<Updater.Phase.UpToDate>(updater.Now);
    });

    [Fact]
    public void A_download_that_failed_says_why_and_where_to_get_it_by_hand() => OneThread.Run(async () =>
    {
        using var github = new GitHub();
        github.Publish("2026.12.08");
        var installer = new Installer { Fails = new UpdateException("不一样") };
        var updater = github.Updater(Now, new(), installer);
        await updater.Check();
        Assert.Equal(("没能更新到 2026.12.08", "不一样"), (updater.Status.Title, updater.Status.Problem?.Title));
        Assert.Equal("打开发布页", Assert.Single(updater.Status.Problem!.Actions).Label);
        github.Down = true;
        updater = github.Updater(Now, new(), installer);
        await updater.Check();
        Assert.Equal(("没能检查更新", "连不上 GitHub"), (updater.Status.Title, updater.Status.Problem?.Title));
    });

    [Fact]
    public void One_run_from_source_asks_nobody() => OneThread.Run(async () =>
    {
        var updater = new Updater("0", "nowhere", new());
        await updater.Check();
        Assert.False(updater.Enabled);
        Assert.Equal("这个 Janus 不会自己更新", updater.Status.Title);
        Assert.Empty(updater.VersionNotes);
    });

    [Fact]
    public void Restarting_to_update_asks_first_when_the_steward_is_at_work() => OneThread.Run(async () =>
    {
        using var github = new GitHub();
        github.Publish("2026.12.08");
        using var service = new FakeService();
        var (installer, effects) = (new Installer(), new NoEffects());
        var updater = github.Updater(Now, new(), installer);
        updater.Automatic = false;
        var store = new AppStore(new(new("http://127.0.0.1:1"), () => "token", service), new(effects, new(), Now) { Updater = updater });
        updater.IsBusy = store.BusyForUpdate;
        await updater.Check();
        await updater.Download();
        service.Says("/api/meta", """{"atWork":[],"stewardAtWork":true}""");
        await store.Update(UpdateAction.Restart);
        Assert.Equal("现在重启并更新？", effects.Asked?.Title);
        Assert.Null(installer.Replaced);
        service.Says("/api/meta", """{"atWork":[]}""");
        await store.Update(UpdateAction.Restart);
        Assert.Equal("2026.12.08", installer.Replaced);
    });

    /// <summary>Velopack's own part: a file changed on the way is not kept, and one left from before is not taken for it.</summary>
    [Fact]
    public async Task Only_what_the_release_says_stays_on_the_disk()
    {
        using var scratch = new Scratch();
        using var github = new GitHub();
        github.Publish("2026.12.08");
        var release = (await github.Releases.Find(Channel.Stable, Now, TestContext.Current.CancellationToken)).Release!;
        var installer = new VelopackInstaller(github.Http, new TestVelopackLocator("Janus", "2026.1207.3", scratch.Path));
        var file = Path.Combine(scratch.Path, release.Full.Name);
        await File.WriteAllTextAsync(file, "left from before", TestContext.Current.CancellationToken);
        github.Broken = true;
        await Assert.ThrowsAsync<UpdateException>(() => installer.Bring(release, _ => { }, TestContext.Current.CancellationToken));
        Assert.Empty(Directory.EnumerateFiles(scratch.Path, "*.nupkg*"));
        github.Broken = false;
        await installer.Bring(release, _ => { }, TestContext.Current.CancellationToken);
        Assert.Equal("all of 2026.12.08", await File.ReadAllTextAsync(file, TestContext.Current.CancellationToken));
    }

    private sealed class Installer : IUpdateInstaller
    {
        public Exception? Fails { get; init; }
        public string? Replaced { get; private set; }
        public long Size(UpdateRelease release) => release.Full.Size;
        public Task Bring(UpdateRelease release, Action<double> done, CancellationToken stop) => Fails is null ? Task.CompletedTask : Task.FromException(Fails);
        public void Replace(UpdateRelease release) => Replaced = release.Version;
    }

    /// <summary>GitHub's API of a repository with releases.</summary>
    private sealed class GitHub : HttpMessageHandler
    {
        private readonly List<(string Version, string Json)> releases = [];
        private readonly ECDsa key = ECDsa.Create(ECCurve.NamedCurves.nistP256), spare = ECDsa.Create(ECCurve.NamedCurves.nistP256);

        public GitHub() => Http = new(this, disposeHandler: false);
        public HttpClient Http { get; }
        public Dictionary<string, byte[]> Files { get; } = [];
        public Releases Releases => new(Http, new("https://github.test/repo"), new(Public(key), Public(spare)));
        public bool SignsWithSpare { get; init; }
        public static string Public(ECDsa key) => Convert.ToBase64String(key.ExportSubjectPublicKeyInfo());
        public static byte[] Sign(ECDsa key, byte[] said) => key.SignData(said, HashAlgorithmName.SHA256, DSASignatureFormat.Rfc3279DerSequence);
        public bool Down { get; set; }
        public bool Broken { get; set; }

        public Updater Updater(string version, Defaults defaults, IUpdateInstaller installer) =>
            new(version, "nowhere", defaults, Releases, installer, new() { Quiet = TimeSpan.FromMilliseconds(20) });

        public void Publish(string version, bool windows = true, (string Field, string Value)? change = null)
        {
            var name = $"Janus-Update-Windows-{version}-full.nupkg";
            var content = $"all of {version}";
            Files[$"/{name}"] = Encoding.UTF8.GetBytes(content);
            var said = new Dictionary<string, string>
            {
                ["platform"] = "windows", ["version"] = version, ["minimumSystemVersion"] = "10.0.22000", ["name"] = name, ["sha256"] = Convert.ToHexStringLower(SHA256.HashData(Encoding.UTF8.GetBytes(content))),
            };
            if (change is { } c) said[c.Field] = c.Value;
            string Fields(params string[] names) => string.Join(',', names.Select(n => $"\"{n}\":\"{said[n]}\""));
            var part = $$"""{{{Fields("platform", "version", "minimumSystemVersion")}},"files":[{"kind":"full","size":{{content.Length}},{{Fields("name", "sha256")}}}]}""";
            Files[$"/{version}.json"] = windows ? List(part, Convert.ToBase64String(Sign(SignsWithSpare ? spare : key, Encoding.UTF8.GetBytes(part)))) : Encoding.UTF8.GetBytes("""{"platforms":{"mac":{"manifest":"{}"}}}""");
            releases.Insert(0, (version, $$"""{"tag_name":"v{{version}}","body":"改了什么","html_url":"https://github.test/{{version}}","assets":[{"name":"{{name}}","browser_download_url":"https://files.test/{{name}}"},{"name":"Janus-Update-manifest.json","browser_download_url":"https://files.test/{{version}}.json"}]}"""));
        }

        /// <summary>A release's list with Windows' part <paramref name="said"/>, beside platforms this app does not know.</summary>
        public static byte[] List(string said, string? signature)
        {
            var mine = signature is null ? Json.Of(("manifest", said)) : Json.Of(("manifest", said), ("signature", signature));
            return Encoding.UTF8.GetBytes(Json.Of(("platforms", Json.Of(("plan9", Json.Of(("manifest", "?"))), ("windows", mine)))).ToString());
        }

        /// <summary>Windows' part of the list at <paramref name="path"/>, and what signs it.</summary>
        public (string Said, byte[] Signature) Part(string path) =>
            Json.Parse(Files[path])["platforms"]["windows"] is var mine ? (mine["manifest"].Str, Convert.FromBase64String(mine["signature"].Str)) : default;

        protected override async Task<HttpResponseMessage> SendAsync(HttpRequestMessage request, CancellationToken cancellationToken)
        {
            await Task.Yield();
            if (Down) throw new HttpRequestException("refused");
            var path = request.RequestUri!.AbsolutePath;
            var body = Files.GetValueOrDefault(path) ?? (path switch
            {
                "/repo/releases/latest" => releases.FirstOrDefault(r => !Versions.IsCandidate(r.Version)).Json,
                "/repo/git/matching-refs/tags/v" => $"[{string.Join(',', releases.Select(r => $$"""{"ref":"refs/tags/v{{r.Version}}"}"""))}]",
                _ when path.StartsWith("/repo/releases/tags/v", StringComparison.Ordinal) => releases.FirstOrDefault(r => path.EndsWith("/v" + r.Version, StringComparison.Ordinal)).Json,
                _ => null,
            } is { } said ? Encoding.UTF8.GetBytes(said) : null);
            if (Broken && path.EndsWith(".nupkg", StringComparison.Ordinal)) body = [.. body!.Reverse()];
            return body is null ? new(HttpStatusCode.NotFound) : new(HttpStatusCode.OK) { Content = new ByteArrayContent(body) };
        }
    }
}
