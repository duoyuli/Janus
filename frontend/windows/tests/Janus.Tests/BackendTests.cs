using System.Net;
using Janus.Base;
using Janus.Platform;
using Janus.State;
using static Janus.Tests.OneThread;

namespace Janus.Tests;

public sealed class BackendTests
{
    /// <summary>A computer with ports, a Janus home and whoever holds it.</summary>
    private sealed class Machine : IServices, IDisposable
    {
        private readonly Scratch scratch = new();
        private readonly List<Backend> apps = [];
        public JanusHome Home => new(scratch.Path);
        public int? Holder { get; set; }
        public HashSet<int> Taken { get; } = [];
        /// <summary>Which address answers, for which home and release.</summary>
        public Dictionary<string, (string Home, string Version)> Answering { get; } = [];
        public List<Service> Started { get; } = [];
        public List<int> Ended { get; } = [];
        /// <summary>What happens when a service is started.</summary>
        public Action<Service> OnStart { get; set; } = _ => { };

        public Backend Backend(string version = "1.0", string? addr = null)
        {
            LanguageSettings.Shared.Selection = AppLanguage.Chinese;
            File.WriteAllText(Path.Combine(scratch.Path, "janus-server.exe"), "");
            var env = new Dictionary<string, string> { ["JANUS_HOME"] = Home.Path };
            if (addr is not null) env["JANUS_ADDR"] = addr;
            Backend made = new(Home, env, this, address => Task.FromResult(Answering.TryGetValue(address.Authority, out var a)
                ? Json.Of(("home", a.Home), ("version", a.Version)) : null), version, scratch.Path,
                new() { Owner = TimeSpan.FromMilliseconds(200), Start = TimeSpan.FromMilliseconds(400), Letting = TimeSpan.FromMilliseconds(200), Between = TimeSpan.FromMilliseconds(10) });
            apps.Add(made);
            return made;
        }

        public int? LockHolder(string pidFile) => pidFile == Home.PidFile ? Holder : null;
        /// <summary>The service that runs under a pid, for an app after the one that started it.</summary>
        public IRunning? Find(int pid, long since) => Started.LastOrDefault(s => s.Pid == pid && s.Since == since && !s.Ended);
        public int? Free(IPAddress host, int port) => port == 0 ? 50000 : Taken.Contains(port) ? null : port;

        public void End(int pid)
        {
            Ended.Add(pid);
            if (Holder == pid) (Holder, _) = (null, Answering.Remove("127.0.0.1:7878"));
        }

        public IRunning Start(string program, IReadOnlyDictionary<string, string> environment, string log)
        {
            var service = new Service(environment, log);
            Started.Add(service);
            OnStart(service);
            return service;
        }

        public void Dispose()
        {
            // As at the app's end: a file it has open keeps its folder.
            foreach (var app in apps) app.Stop();
            scratch.Dispose();
        }
    }

    private sealed class Service(IReadOnlyDictionary<string, string> environment, string log) : IRunning
    {
        private readonly TaskCompletionSource<int> ending = new();
        public IReadOnlyDictionary<string, string> Environment { get; } = environment;
        public string Address => Environment["JANUS_ADDR"];
        public int Pid => 42;
        public long Since => 7;
        public bool Ended => ending.Task.IsCompleted;
        public Task<int> Ending => ending.Task;
        public void End() => ending.TrySetResult(0);

        public void EndWith(int code) => ending.TrySetResult(code);

        public void Fail(string words)
        {
            Directory.CreateDirectory(Path.GetDirectoryName(log)!);
            File.AppendAllText(log, words + "\n");
            ending.TrySetResult(1);
        }
    }

    /// <summary>Quitting asks with the words for what the server says it cuts off, and not at all about what Janus does on its own; no answer counts as work.</summary>
    [Theory]
    [InlineData("""{"atWork":["c1"],"quitCutsOff":null}""", null)]
    [InlineData("""{"atWork":["c1"],"quitCutsOff":"consolidation"}""", "项目记忆整理还没完成")]
    [InlineData("""{"atWork":["c1","r1"],"quitCutsOff":"work"}""", "还有任务或对话在跑")]
    [InlineData(null, "还有任务或对话在跑")]
    public void Quitting_asks_about_what_it_cuts_off(string? meta, string? said) => Run(async () =>
    {
        using var m = new Machine();
        m.OnStart = s => m.Answering[s.Address] = (m.Home.Path, "1.0");
        using var service = new FakeService();
        var model = new AppModel(m.Backend(), new(service.Effects, new()), _ => service.Api);
        await model.Start();
        if (meta is null) service.Gone = true;
        else service.Says("/api/meta", meta);
        var came = 0;
        Assert.Equal(said is null, await model.MayQuit(() => came++));
        Assert.Equal(said is null ? 0 : 1, came);
        if (said is null) Assert.Null(service.Effects.Asked);
        else Assert.Contains(said, service.Effects.Asked?.Text, StringComparison.Ordinal);
        service.Effects.Yes = true;
        Assert.True(await model.MayQuit(() => { }));
    });

    [Fact]
    public void It_starts_its_own_and_ends_it() => Run(async () =>
    {
        using var m = new Machine();
        m.OnStart = s => m.Answering[s.Address] = (m.Home.Path, "1.0");
        var backend = m.Backend();
        await backend.Start();
        Assert.IsType<Backend.Phase.Ready>(backend.Now);
        Assert.Equal((true, "127.0.0.1:7878"), (backend.Owned, backend.Address));
        backend.Stop();
        Assert.True(m.Started.Single().Ended);
        await Task.Delay(30);
        Assert.IsType<Backend.Phase.Ready>(backend.Now);
    });

    [Fact]
    public void The_service_runs_on_the_node_the_app_brings_unless_the_person_chose_one() => Run(async () =>
    {
        using var m = new Machine();
        m.OnStart = s => m.Answering[s.Address] = (m.Home.Path, "1.0");
        var backend = m.Backend();
        await backend.Start();
        Assert.False(m.Started[^1].Environment.ContainsKey("JANUS_NODE"));
        m.Answering.Clear();
        var node = Path.Combine(m.Home.Path, "node", "node.exe");
        Directory.CreateDirectory(Path.GetDirectoryName(node)!);
        File.WriteAllText(node, "");
        await backend.Start();
        Assert.Equal(node, m.Started[^1].Environment["JANUS_NODE"]);
        Assert.StartsWith(Path.GetDirectoryName(node) + ";", m.Started[^1].Environment["PATH"], StringComparison.Ordinal);
        m.Answering.Clear();
        File.WriteAllText(m.Home.Config, "node = \"other\"\n");
        await backend.Start();
        Assert.False(m.Started[^1].Environment.ContainsKey("JANUS_NODE"));
    });

    /// <summary>A computer without a library the service needs ends it before it writes a line (0xC0000135).</summary>
    [Fact]
    public void One_that_windows_could_not_run_is_said_to_miss_files() => Run(async () =>
    {
        using var m = new Machine();
        Directory.CreateDirectory(m.Home.Logs);
        File.WriteAllText(m.Home.ServiceLog, "a line of an earlier run\n");
        m.OnStart = s => s.EndWith(unchecked((int)0xC0000135));
        var backend = m.Backend();
        await backend.Start();
        var problem = Assert.IsType<Backend.Phase.Failed>(backend.Now).Problem;
        Assert.Equal(("Windows 没能运行 Janus 服务，它缺少要用的文件", "janus-server.exe: 0xC0000135"), (problem.Title, problem.Detail));
    });

    [Fact]
    public void It_uses_one_that_runs_and_leaves_it_running() => Run(async () =>
    {
        using var m = new Machine();
        m.Answering["127.0.0.1:7878"] = (m.Home.Path + Path.DirectorySeparatorChar, "1.0");
        var backend = m.Backend();
        await backend.Start();
        Assert.IsType<Backend.Phase.Ready>(backend.Now);
        Assert.Empty(m.Started);
        backend.Stop();
        Assert.Empty(m.Ended);
    });

    [Fact]
    public void One_left_by_an_app_that_is_gone_is_taken_over_and_ended() => Run(async () =>
    {
        // Elsewhere an app that lets others read the file does not keep them from writing it.
        Assert.SkipUnless(OperatingSystem.IsWindows(), "Windows only");
        using var m = new Machine();
        m.OnStart = s => (m.Answering[s.Address], m.Holder) = ((m.Home.Path, "1.0"), s.Pid);
        var first = m.Backend();
        await first.Start();
        // While its app runs, another only uses it.
        var beside = m.Backend();
        await beside.Start();
        Assert.False(beside.Owned);
        beside.Stop();
        Assert.False(m.Started.Single().Ended);

        // It crashed: the file is as it was, and nobody has it open.
        first.Stop();
        Assert.Equal(0, new FileInfo(m.Home.OwnService).Length);
        m.Started.Clear();
        m.Start("", new Dictionary<string, string> { ["JANUS_ADDR"] = "127.0.0.1:7878" }, "");
        File.WriteAllText(m.Home.OwnService, "42 7");
        var next = m.Backend();
        await next.Start();
        Assert.IsType<Backend.Phase.Ready>(next.Now);
        Assert.True(next.Owned);
        Assert.Single(m.Started);
        next.Stop();
        Assert.True(m.Started.Single().Ended);
    });

    /// <summary>A virus scanner or an indexer reads the file for a moment, as they read any: the service is taken over, and one just started is named.</summary>
    [Theory]
    [InlineData(true)]
    [InlineData(false)]
    public void Whoever_reads_the_file_keeps_no_app_from_its_service(bool left) => Run(async () =>
    {
        Assert.SkipUnless(OperatingSystem.IsWindows(), "Windows only");
        using var m = new Machine();
        m.OnStart = s => (m.Answering[s.Address], m.Holder) = ((m.Home.Path, "1.0"), s.Pid);
        if (left) m.Start("", new Dictionary<string, string> { ["JANUS_ADDR"] = "127.0.0.1:7878" }, "");
        Directory.CreateDirectory(Path.GetDirectoryName(m.Home.OwnService)!);
        File.WriteAllText(m.Home.OwnService, left ? "42 7" : "");
        using var reader = new FileStream(m.Home.OwnService, FileMode.Open, FileAccess.Read, FileShare.ReadWrite | FileShare.Delete);
        var backend = m.Backend();
        await backend.Start();
        Assert.True(backend.Owned);
        Assert.Equal("42 7", await new StreamReader(reader).ReadToEndAsync(TestContext.Current.CancellationToken));
        var beside = m.Backend();
        await beside.Start();
        Assert.False(beside.Owned);
        backend.Stop();
        Assert.True(m.Started.Single().Ended);
    });

    [Theory]
    [InlineData("42 8", 42)] // The pid is another process's by now.
    [InlineData("42 7", 9)] // Another service holds the home.
    [InlineData("", 42)]
    public void One_the_file_does_not_name_is_left_running(string said, int holder) => Run(async () =>
    {
        using var m = new Machine { Holder = holder };
        m.Start("", new Dictionary<string, string> { ["JANUS_ADDR"] = "127.0.0.1:7878" }, "");
        m.Answering["127.0.0.1:7878"] = (m.Home.Path, "1.0");
        Directory.CreateDirectory(Path.GetDirectoryName(m.Home.OwnService)!);
        File.WriteAllText(m.Home.OwnService, said);
        var backend = m.Backend();
        await backend.Start();
        Assert.False(backend.Owned);
        backend.Stop();
        Assert.False(m.Started.Single().Ended);
    });

    [Fact]
    public void A_janus_of_another_home_on_the_port_is_not_used() => Run(async () =>
    {
        using var m = new Machine();
        m.Answering["127.0.0.1:7878"] = (Path.Combine(m.Home.Path, "other"), "1.0");
        m.Taken.Add(7878);
        m.OnStart = s => m.Answering[s.Address] = (m.Home.Path, "1.0");
        var backend = m.Backend();
        await backend.Start();
        Assert.Equal("127.0.0.1:7879", backend.Address);
        Assert.Equal("端口 7878 被其他程序占用，改用 7879", backend.Notice);
    });

    [Fact]
    public void One_that_holds_the_home_on_another_port_is_found_by_its_log() => Run(async () =>
    {
        using var m = new Machine();
        Directory.CreateDirectory(m.Home.Logs);
        File.WriteAllText(m.Home.JanusLog, $"x http://127.0.0.1:9000  ·  home {m.Home.Path}\nlater line\n");
        m.Holder = 7;
        m.Answering["127.0.0.1:9000"] = (m.Home.Path, "1.0");
        var backend = m.Backend();
        await backend.Start();
        Assert.IsType<Backend.Phase.Ready>(backend.Now);
        Assert.Equal("127.0.0.1:9000", backend.Address);
    });

    [Fact]
    public void One_that_does_not_answer_is_offered_to_be_stopped() => Run(async () =>
    {
        using var m = new Machine { Holder = 7 };
        m.OnStart = s => m.Answering[s.Address] = (m.Home.Path, "1.0");
        var backend = m.Backend();
        await backend.Start();
        Assert.IsType<Backend.Phase.Held>(backend.Now);
        Assert.Empty(m.Started);
        await backend.StopRunning();
        Assert.Equal([7], m.Ended);
        await backend.Start();
        Assert.IsType<Backend.Phase.Ready>(backend.Now);
    });

    [Theory]
    [InlineData("1.0", true)]
    [InlineData("0", false)]
    public void One_of_another_release_is_not_used_unless_the_app_runs_from_source(string app, bool stale) => Run(async () =>
    {
        using var m = new Machine();
        m.Answering["127.0.0.1:7878"] = (m.Home.Path, "0.9");
        var backend = m.Backend(app);
        await backend.Start();
        Assert.Equal(stale, backend.Now is Backend.Phase.Stale);
    });

    [Fact]
    public void A_port_lost_while_it_starts_is_given_up_for_the_next() => Run(async () =>
    {
        using var m = new Machine();
        m.OnStart = s =>
        {
            if (m.Started.Count == 1) s.Fail("Error: 通常每个套接字地址只允许使用一次。 (os error 10048)");
            else m.Answering[s.Address] = (m.Home.Path, "1.0");
        };
        var backend = m.Backend();
        await backend.Start();
        Assert.IsType<Backend.Phase.Ready>(backend.Now);
        Assert.Equal("127.0.0.1:7879", backend.Address);
        await Task.Delay(50);
        Assert.IsType<Backend.Phase.Ready>(backend.Now);
    });

    [Fact]
    public void One_that_ends_says_why_with_the_end_of_its_log() => Run(async () =>
    {
        using var m = new Machine();
        m.OnStart = s => m.Answering[s.Address] = (m.Home.Path, "1.0");
        var backend = m.Backend();
        await backend.Start();
        m.Started[0].Fail("数据库打不开");
        await Until(() => backend.Now is Backend.Phase.Failed, "the failure");
        var problem = ((Backend.Phase.Failed)backend.Now).Problem;
        Assert.Equal(("Janus 服务退出了（退出码 1）", "数据库打不开"), (problem.Title, problem.Detail));
        Assert.False(backend.Owned);
    });

    /// <summary>It may be upgrading the data: trying again waits for the same one, and starts no second.</summary>
    [Fact]
    public void One_that_is_slow_to_start_is_waited_for_again_and_not_ended() => Run(async () =>
    {
        using var m = new Machine();
        var backend = m.Backend();
        await backend.Start();
        Assert.IsType<Backend.Phase.Failed>(backend.Now);
        var again = backend.Start();
        Assert.IsType<Backend.Phase.Starting>(backend.Now);
        m.Answering[m.Started[0].Address] = (m.Home.Path, "1.0");
        await again;
        Assert.IsType<Backend.Phase.Ready>(backend.Now);
        Assert.False(m.Started.Single().Ended);
        Assert.True(backend.Owned);
    });

    [Fact]
    public void A_slow_one_that_ends_after_all_is_started_again() => Run(async () =>
    {
        using var m = new Machine();
        var backend = m.Backend();
        await backend.Start();
        m.Started[0].Fail("数据库打不开");
        await Until(() => !backend.Owned, "its end");
        Assert.Equal("Janus 服务退出了（退出码 1）", ((Backend.Phase.Failed)backend.Now).Problem.Title);
        m.OnStart = s => m.Answering[s.Address] = (m.Home.Path, "1.0");
        await backend.Start();
        Assert.IsType<Backend.Phase.Ready>(backend.Now);
        Assert.Equal(2, m.Started.Count);
    });

    [Fact]
    public void One_that_never_answers_is_said_and_no_developer_words_are_used_when_installed() => Run(async () =>
    {
        using var m = new Machine();
        var backend = m.Backend();
        await backend.Start();
        Assert.Equal("Janus 服务 30 秒内没有响应", ((Backend.Phase.Failed)backend.Now).Problem.Title);
        var bad = m.Backend(addr: "nowhere");
        await bad.Start();
        var problem = ((Backend.Phase.Failed)bad.Now).Problem;
        Assert.DoesNotContain("JANUS_ADDR", problem.Fix, StringComparison.Ordinal);
    });
}
