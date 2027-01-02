using System.Net;
using System.Text.RegularExpressions;
using Janus.Base;

namespace Janus.Platform;

/// <summary>
/// The orchestrator behind the window. On launch the app looks for a Janus serving this Janus home: at the configured address
/// (`JANUS_ADDR`, else `addr` in config.toml, else 127.0.0.1:7878), then at the one the Janus holding the lock on `janus.pid`
/// logged. Otherwise it starts the service beside it, on the configured port or the next free one, and ends it when the app
/// quits; one that an app before it started and left behind (it crashed, or was ended) is taken as its own. A running Janus of another release is not used: its data may not be upgraded. The app says so and offers to
/// stop it and start its own, as it does for one that holds the home and does not answer.
/// </summary>
// @project-doc docs/architecture/20261227-windows_app.md#service
public sealed partial class Backend : Observable
{
    public abstract record Phase
    {
        private Phase() { }
        public sealed record Starting(string Line) : Phase;
        public sealed record Ready : Phase;
        public sealed record Failed(Problem Problem) : Phase;
        /// <summary>A Janus of another release runs.</summary>
        public sealed record Stale(string Line) : Phase;
        /// <summary>A Janus holds this home but does not answer.</summary>
        public sealed record Held(string Line) : Phase;
    }

    /// <summary>What it waits for, and how long: a test waits less.</summary>
    public sealed record Waits
    {
        /// <summary>For a Janus holding the home to answer: it may be upgrading the data.</summary>
        public TimeSpan Owner { get; init; } = TimeSpan.FromSeconds(15);
        /// <summary>For the one the app started.</summary>
        public TimeSpan Start { get; init; } = TimeSpan.FromSeconds(30);
        /// <summary>For one that was ended to let the home go.</summary>
        public TimeSpan Letting { get; init; } = TimeSpan.FromSeconds(5);
        public TimeSpan Between { get; init; } = TimeSpan.FromMilliseconds(300);
    }

    /// <summary>Asks the service at an address for `/api/meta`; null when none answers there in time.</summary>
    public delegate Task<Json?> AskMeta(Uri address);

    private readonly IReadOnlyDictionary<string, string> env;
    private readonly IServices services;
    private readonly AskMeta ask;
    private readonly string version;
    private readonly string beside;
    private readonly Waits waits;
    private readonly string configured;
    private Phase phase = new Phase.Starting(L.Text("正在启动 Janus 服务…"));
    private IRunning? running;
    /// <summary>Open while this app has a service of its own, which it names: the system closes it with the app, however that ends, so another app can take the service over only then.</summary>
    private FileStream? claim;

    /// <param name="version">This app's release; "0" when it runs from source.</param>
    /// <param name="beside">The folder the app is in, where its service is too.</param>
    public Backend(JanusHome home, IReadOnlyDictionary<string, string> env, IServices services, AskMeta ask, string version, string beside, Waits? waits = null)
    {
        (Home, this.env, this.services, this.ask, this.version, this.beside, this.waits) = (home, env, services, ask, version, beside, waits ?? new());
        configured = env.GetValueOrDefault("JANUS_ADDR") is { Length: > 0 } said ? said : Setting("addr") ?? "127.0.0.1:7878";
        Address = configured;
    }

    public JanusHome Home { get; }

    public Phase Now
    {
        get => phase;
        private set => Set(ref phase, value);
    }

    /// <summary>The address in use: the configured one, or the one the app moved to.</summary>
    public string Address { get; private set; }
    public Uri Url => new($"http://{Address}");
    /// <summary>Why the address differs from the configured one.</summary>
    public string? Notice { get; private set; }
    /// <summary>Whether the app started the service it uses, and so ends it.</summary>
    public bool Owned => running is not null;

    /// <summary>An app run from source is a developer's: only its start pages name developer commands and variables.</summary>
    private bool FromSource => version == "0";

    /// <summary>A text setting of config.toml (`key = "value"` lines).</summary>
    private string? Setting(string key)
    {
        try
        {
            foreach (var line in File.ReadLines(Home.Config))
            {
                var at = line.IndexOf('=', StringComparison.Ordinal);
                if (at < 0 || line[..at].Trim() != key) continue;
                var value = line[(at + 1)..].Trim();
                if (value.Length >= 2 && value[0] == '"' && value[^1] == '"') return value[1..^1];
            }
        }
        catch (Exception e) when (e is IOException or UnauthorizedAccessException)
        {
            // No settings yet: the built-in address.
        }
        return null;
    }

    /// <summary>Connect to a Janus serving this home, or start one. One this app started that has not answered yet is waited for again: it may be
    /// upgrading the data. Any other of its own is ended first: found again on its port it would pass for one the app does not own.</summary>
    public async Task Start()
    {
        if (Now is Phase.Failed && running is { Ended: false } still)
        {
            Now = new Phase.Starting(L.Text("Janus 服务还在启动，接着等它应答…"));
            if (await Settled(still)) return;
        }
        Stop();
        Now = new Phase.Starting(L.Text("正在连接 Janus 服务…"));
        (Address, Notice) = (configured, null);
        if (await Meta(configured) is { } meta)
        {
            Use(meta);
            return;
        }
        if (services.LockHolder(Home.PidFile) is not null && await Join()) return;
        if (Program() is not { } program)
        {
            Now = new Phase.Failed(FromSource
                ? new(L.Text("找不到 Janus 服务程序"), L.Text("源码运行先 just install，或者设置 JANUS_SERVER_BIN。")) { Owner = Problem.Party.User }
                : new(L.Text("应用里缺少 Janus 服务程序"), L.Text("安装包可能不完整。重新下载安装 Janus。")) { Owner = Problem.Party.User });
            return;
        }
        await Launch(program);
    }

    /// <summary>A Janus already holds this home, maybe on another port: wait for it to answer. Whether the page now says how that ended; false when
    /// it ended meanwhile, and the app starts its own.</summary>
    private async Task<bool> Join()
    {
        var other = LoggedAddress() ?? configured;
        Now = new Phase.Starting(L.Text($"另一个 Janus 正在使用 {Home.Path}，等它应答…"));
        var until = DateTime.UtcNow + waits.Owner;
        while (services.LockHolder(Home.PidFile) is not null)
        {
            if (await Meta(other) is { } meta)
            {
                Address = other;
                Notice = other == configured ? null : L.Text($"已在运行的 Janus 使用 {other}");
                Use(meta);
                return true;
            }
            if (DateTime.UtcNow >= until)
            {
                Now = new Phase.Held(L.Text($"另一个 Janus 正在使用 {Home.Path}，但 {(int)waits.Owner.TotalSeconds} 秒没有应答（{other}），可能卡住了。停止它，应用就启动自己的服务。"));
                return true;
            }
            await Task.Delay(waits.Between);
        }
        return false;
    }

    private void Use(Json meta)
    {
        var server = meta["version"].String;
        if (FromSource || server == version) TakeOver();
        Now = FromSource || server == version
            ? new Phase.Ready()
            : new Phase.Stale(L.Text($"正在运行的是另一个版本的 Janus 服务（{server ?? L.Text("旧版本")}），应用是 {version}。停掉它，应用就启动这个版本自带的服务。"));
    }

    private async Task Launch(string program)
    {
        // The port can be taken between the look and the service binding it: try a few.
        var tried = new HashSet<int>();
        for (var attempt = 0; attempt < 3; attempt++)
        {
            if (Split(configured) is not var (host, port) || FreePort(host, port, tried) is not { } free)
            {
                Now = new Phase.Failed(new(L.Text($"{configured} 不是有效的监听地址"),
                    FromSource ? L.Text("检查 JANUS_ADDR 或 config.toml 的 addr。") : L.Text($"检查 {Home.Config} 里的 addr。")) { Owner = Problem.Party.User });
                return;
            }
            tried.Add(free);
            Address = $"{host}:{free}";
            Notice = free == port ? null : L.Text($"端口 {Text(port)} 被其他程序占用，改用 {Text(free)}");
            Now = new Phase.Starting(Notice is null ? L.Text("正在启动 Janus 服务…") : L.Text($"{Notice}，正在启动 Janus 服务…"));
            IRunning started;
            try
            {
                started = services.Start(program, ServiceEnvironment(), Home.ServiceLog);
            }
            catch (Exception e) when (e is System.ComponentModel.Win32Exception or IOException or UnauthorizedAccessException)
            {
                Now = new Phase.Failed(new(L.Text("Janus 服务程序没能运行"), L.Text("点「重试」。还不行的话重新下载安装 Janus，并把详细信息反馈给我们。"), e.Message));
                return;
            }
            Own(started);
            if (await Settled(started)) return;
        }
    }

    /// <summary>Wait for a service the app started to answer. Whether the page now says how that went; false when it lost the race for its port,
    /// and is to be started on another.</summary>
    private async Task<bool> Settled(IRunning started)
    {
        var until = DateTime.UtcNow + waits.Start;
        while (running == started && !started.Ended && DateTime.UtcNow < until)
        {
            if (await Meta(Address) is not null)
            {
                if (running == started) Now = new Phase.Ready();
                return true;
            }
            await Task.Delay(waits.Between);
        }
        // Ended by the person meanwhile (they quit, or it is started again).
        if (running != started && Now is not Phase.Failed) return true;
        if (!started.Ended)
        {
            // It goes on: it is not known to be stuck, and ended while it upgrades the data it would only begin again.
            Now = new Phase.Failed(new(L.Text("Janus 服务 30 秒内没有响应"), L.Text("电脑很忙或数据很多时会这样。服务还在启动，点「重试」接着等，不会打断它。一直这样的话，退出 Janus 再打开；原因多半在日志的最后几行（详细信息里）。"),
                LogTail()) { Owner = Problem.Party.Wait });
            return true;
        }
        // Lost the race for the port: another is to be tried; any other end stands, as `Watch` says it.
        return !PortTaken(LogTail(6));
    }

    /// <summary>Says so when the service ends on its own, while it starts or later.</summary>
    private async Task Watch(IRunning started)
    {
        var code = await started.Ending;
        if (running != started) return;
        running = null;
        LetGo();
        if (NeverRan(code))
        {
            // It wrote nothing: the log's last lines are of an earlier run.
            Now = new Phase.Failed(new(L.Text("Windows 没能运行 Janus 服务，它缺少要用的文件"), L.Text("重新下载安装 Janus。还不行的话，把详细信息反馈给我们。"), $"janus-server.exe: 0x{code:X8}"));
            return;
        }
        Now = new Phase.Failed(new(L.Text($"Janus 服务退出了（退出码 {code}）"), L.Text("点「重试」重新启动。又退出的话，原因多半在日志的最后几行（详细信息里），把它反馈给我们。"), LogTail()));
    }

    /// <summary>Whether Windows ended a program before its first line: a library it needs is missing, damaged or of another make
    /// (STATUS_DLL_NOT_FOUND, STATUS_INVALID_IMAGE_FORMAT, STATUS_ENTRYPOINT_NOT_FOUND, STATUS_DLL_INIT_FAILED).</summary>
    internal static bool NeverRan(int code) => unchecked((uint)code) is 0xC0000135 or 0xC000007B or 0xC0000139 or 0xC0000142;

    /// <summary>What the service starts with. The app brings a Node.js of its own (`node` beside it), so the computer needs none: the agents' programs
    /// run on it and are installed with its npm. One the person chose (`JANUS_NODE`, `node` in config.toml) wins.</summary>
    private Dictionary<string, string> ServiceEnvironment()
    {
        var with = new Dictionary<string, string>(env, StringComparer.OrdinalIgnoreCase) { ["JANUS_ADDR"] = Address };
        var node = Path.Combine(beside, "node", "node.exe");
        if (!File.Exists(node)) return with;
        with["PATH"] = Path.GetDirectoryName(node) + ";" + with.GetValueOrDefault("PATH");
        if (string.IsNullOrEmpty(with.GetValueOrDefault("JANUS_NODE")) && Setting("node") is null) with["JANUS_NODE"] = node;
        return with;
    }

    /// <summary>End the service the app started. One it found running is left alone.</summary>
    public void Stop()
    {
        var started = running;
        running = null;
        started?.End();
        LetGo();
    }

    private void Own(IRunning started)
    {
        running = started;
        claim ??= Claim();
        if (claim is not null)
        {
            claim.SetLength(0);
            claim.Write(System.Text.Encoding.ASCII.GetBytes($"{Text(started.Pid)} {started.Since.ToString(System.Globalization.CultureInfo.InvariantCulture)}"));
            claim.Flush();
        }
        _ = Watch(started);
    }

    /// <summary>The service that answers was started by an app that is gone: it is this one's now, and stops with it. One started in another way is not in the file, and is left alone.</summary>
    private void TakeOver()
    {
        if (Claim() is not { } left) return;
        claim = left;
        var said = new StreamReader(left).ReadToEnd().Split(' ');
        if (said.Length == 2 && int.TryParse(said[0], out var pid) && long.TryParse(said[1], out var since) && services.LockHolder(Home.PidFile) == pid && services.Find(pid, since) is { } found) Own(found);
        else LetGo();
    }

    /// <summary>The file that says whose the service is; null while another app has it open, or it cannot be written.</summary>
    private FileStream? Claim()
    {
        try
        {
            Directory.CreateDirectory(Path.GetDirectoryName(Home.OwnService)!);
            // Shared for reading: another app writes it and is refused all the same, while a virus scanner or an
            // indexer that happens to read it would refuse this one, and the service would be nobody's.
            return new(Home.OwnService, FileMode.OpenOrCreate, FileAccess.ReadWrite, FileShare.Read);
        }
        catch (Exception e) when (e is IOException or UnauthorizedAccessException)
        {
            return null;
        }
    }

    private void LetGo()
    {
        claim?.SetLength(0);
        claim?.Dispose();
        claim = null;
    }

    /// <summary>End the Janus that holds this home, and wait for it to let go. Only the lock's holder is ended, never a process the pid of a file left
    /// behind now names.</summary>
    public async Task StopRunning()
    {
        if (services.LockHolder(Home.PidFile) is not { } pid || pid == running?.Pid) return;
        services.End(pid);
        var until = DateTime.UtcNow + waits.Letting;
        while (services.LockHolder(Home.PidFile) is not null && DateTime.UtcNow < until) await Task.Delay(waits.Between);
    }

    /// <summary>`/api/meta` of the Janus at <paramref name="address"/> if it serves this home; anything else there does not count.</summary>
    private async Task<Json?> Meta(string address) =>
        Uri.TryCreate($"http://{address}", UriKind.Absolute, out var url) && await ask(url) is { } meta && meta["home"].String is { } dir && SamePath(dir, Home.Path) ? meta : null;

    /// <summary>The address the Janus holding the home listens on: the last `http://<addr>  ·  home <home>` line of its log.</summary>
    private string? LoggedAddress()
    {
        foreach (var line in Tail(Home.JanusLog, 256 * 1024).Split('\n').Reverse())
            if (Listening().Match(line.TrimEnd()) is { Success: true } m && SamePath(m.Groups[2].Value, Home.Path)) return m.Groups[1].Value;
        return null;
    }

    [GeneratedRegex(@"http://(\S+)\s+·\s+home (.+)$")]
    private static partial Regex Listening();

    /// <summary>As the system says it in its own language, with its number (WSAEADDRINUSE) as Rust writes it.</summary>
    internal static bool PortTaken(string log) => log.Contains("os error 10048", StringComparison.Ordinal);

    internal static bool SamePath(string a, string b) => string.Equals(Plain(a), Plain(b), StringComparison.OrdinalIgnoreCase);

    /// <summary>One way to write a folder's path, whatever links lead there.</summary>
    internal static string Plain(string path)
    {
        var full = Path.TrimEndingDirectorySeparator(Path.GetFullPath(path));
        try { return Directory.ResolveLinkTarget(full, returnFinalTarget: true)?.FullName ?? full; }
        catch (IOException) { return full; }
    }

    internal static (string Host, int Port)? Split(string address)
    {
        var at = address.LastIndexOf(':');
        if (at < 0 || !ushort.TryParse(address[(at + 1)..], out var port)) return null;
        return (at == 0 ? "127.0.0.1" : address[..at], port);
    }

    /// <summary><paramref name="port"/> if nothing listens on it, else the next free one within 20, else one the system picks.</summary>
    private int? FreePort(string host, int port, HashSet<int> skipping)
    {
        if (!IPAddress.TryParse(host == "localhost" ? "127.0.0.1" : host.Trim('[', ']'), out var ip)) return null;
        for (var p = port; p <= Math.Min(port + 20, ushort.MaxValue); p++)
            if (!skipping.Contains(p) && services.Free(ip, p) is { } free) return free;
        return services.Free(ip, 0);
    }

    /// <summary>The service beside the app, else the one `JANUS_SERVER_BIN` names, else the one a source checkout installed.</summary>
    private string? Program() =>
        new[] { Path.Combine(beside, "janus-server.exe"), env.GetValueOrDefault("JANUS_SERVER_BIN") ?? "", Home.Server }.FirstOrDefault(p => p.Length > 0 && File.Exists(p));

    private string LogTail(int lines = 12) => string.Join('\n', Tail(Home.ServiceLog, 64 * 1024).TrimEnd().Split('\n').TakeLast(lines));

    /// <summary>The last <paramref name="most"/> bytes of a log another program is writing; "" when there is none.</summary>
    private static string Tail(string path, int most)
    {
        try
        {
            using var file = new FileStream(path, FileMode.Open, FileAccess.Read, FileShare.ReadWrite | FileShare.Delete);
            file.Seek(-Math.Min(most, file.Length), SeekOrigin.End);
            using var reader = new StreamReader(file);
            return reader.ReadToEnd();
        }
        catch (Exception e) when (e is IOException or UnauthorizedAccessException)
        {
            return "";
        }
    }

    private static string Text(int port) => port.ToString(System.Globalization.CultureInfo.InvariantCulture);
}
