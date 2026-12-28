using System.Collections;

namespace Janus.Base;

/// <summary>The environment variables this process was started with, as Windows reads them: the case of a name does not matter.</summary>
public static class Env
{
    public static Dictionary<string, string> Current() => Of(Environment.GetEnvironmentVariables(), Environment.GetEnvironmentVariable);

    /// <summary>A program that starts another may give it two names that differ only in case (`Path` and `PATH`, as Git's shell and Node do): the value is the one Windows finds
    /// (<paramref name="ask"/>).</summary>
    internal static Dictionary<string, string> Of(IDictionary all, Func<string, string?> ask)
    {
        var env = new Dictionary<string, string>(StringComparer.OrdinalIgnoreCase);
        foreach (DictionaryEntry one in all)
            if (!env.TryAdd((string)one.Key, (string)one.Value!)) env[(string)one.Key] = ask((string)one.Key) ?? (string)one.Value!;
        return env;
    }
}
