using System.Net;
using Janus.Base;
using Janus.Platform;
using static Janus.Tests.OneThread;

namespace Janus.Tests;

public sealed class BackendTests
{
    /// <summary>A computer with ports, a Janus home and whoever holds it.</summary>
    private sealed class Machine : IServices, IDisposable
    {
        private readonly Scratch scratch = new();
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
            return new(Home, env, this, address => Task.FromResult(Answering.TryGetValue(address.Authority, out var a)
                ? Json.Of(("home", a.Home), ("version", a.Version)) : null), version, scratch.Path,
                new() { Owner = TimeSpan.FromMilliseconds(200), Start = TimeSpan.FromMilliseconds(400), Letting = TimeSpan.FromMilliseconds(200), Between = TimeSpan.FromMilliseconds(10) });
        }

        public int? LockHolder(string pidFile) => pidFile == Home.PidFile ? Holder : null;
        public int? Free(IPAddress host, int port) => port == 0 ? 50000 : Taken.Contains(port) ? null : port;

        public void End(int pid)
        {
            Ended.Add(pid);
            if (Holder == pid) (Holder, _) = (null, Answering.Remove("127.0.0.1:7878"));
        }

        public IRunning Start(string program, IReadOnlyDictionary<string, string> environment, string log)
        {
            var service = new Service(environment["JANUS_ADDR"], log);
            Started.Add(service);
            OnStart(service);
            return service;
        }

        public void Dispose() => scratch.Dispose();
    }

    private sealed class Service(string address, string log) : IRunning
    {
        private readonly TaskCompletionSource<int> ending = new();
        public string Address { get; } = address;
        public int Pid => 42;
        public bool Ended => ending.Task.IsCompleted;
        public Task<int> Ending => ending.Task;
        public void End() => ending.TrySetResult(0);

        public void Fail(string words)
        {
            Directory.CreateDirectory(Path.GetDirectoryName(log)!);
            File.AppendAllText(log, words + "\n");
            ending.TrySetResult(1);
        }
    }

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
