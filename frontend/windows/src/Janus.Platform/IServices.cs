using System.Net;

namespace Janus.Platform;

/// <summary>What looking after the service asks of the system: who holds a Janus home, starting a program and ending one.
/// <see cref="WindowsServices"/> in the app; a test has its own.</summary>
public interface IServices
{
    /// <summary>The pid in <paramref name="pidFile"/> while a Janus holds the lock on it (the server's `lock_home`), else null. The
    /// file stays after the server ends and its pid can then be any other process's: only the lock says a Janus runs.</summary>
    int? LockHolder(string pidFile);

    /// <summary>Start <paramref name="program"/> with <paramref name="environment"/>, what it writes going to the end of
    /// <paramref name="log"/>.</summary>
    IRunning Start(string program, IReadOnlyDictionary<string, string> environment, string log);

    /// <summary>The process <paramref name="pid"/> that began at <paramref name="since"/> (<see cref="IRunning.Since"/>), started by an app before this one; null when it is gone, and its number another's.</summary>
    IRunning? Find(int pid, long since);

    /// <summary>End process <paramref name="pid"/>, which holds a Janus home.</summary>
    void End(int pid);

    /// <summary><paramref name="port"/> of <paramref name="host"/> if nothing listens on it (0: one the system picks); null when it is taken.</summary>
    int? Free(IPAddress host, int port);
}

/// <summary>A service the app started.</summary>
public interface IRunning
{
    int Pid { get; }
    /// <summary>When it began, as the system counts: with its pid it names one process for good.</summary>
    long Since { get; }
    bool Ended { get; }
    /// <summary>Its exit code, once it ends.</summary>
    Task<int> Ending { get; }
    /// <summary>End it, and wait until it is gone. The service keeps nothing for its end: what it did is in its database as it is
    /// done, and the agents it runs end with it (`sys::process::Family`).</summary>
    void End();
}
