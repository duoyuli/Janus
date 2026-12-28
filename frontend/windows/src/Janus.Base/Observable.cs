using System.Runtime.CompilerServices;

namespace Janus.Base;

/// <summary>State a view follows: every change says which property it was. Read and changed on the window's thread only.</summary>
public abstract class Observable
{
    /// <summary>The property that changed, by its name.</summary>
    public event Action<string>? Changed;

    /// <summary>Put <paramref name="value"/> in <paramref name="field"/> and tell, unless it is the same.</summary>
    protected bool Set<T>(ref T field, T value, [CallerMemberName] string name = "")
    {
        if (EqualityComparer<T>.Default.Equals(field, value)) return false;
        field = value;
        Changed?.Invoke(name);
        return true;
    }

    protected void Tell([CallerMemberName] string name = "") => Changed?.Invoke(name);
}
