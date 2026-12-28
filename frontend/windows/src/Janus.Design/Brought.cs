using Janus.Platform;
using Microsoft.UI.Xaml;
using Windows.ApplicationModel.DataTransfer;

namespace Janus.Design;

/// <summary>What another program puts on the clipboard or drags over the window. It is that program's code that answers for it, which may fail at any question.</summary>
public static class Brought
{
    /// <summary>Whether <paramref name="data"/> brings something of one of <paramref name="kinds"/> (`StandardDataFormats`); not when its program does not answer.</summary>
    public static bool Has(DataPackageView data, params IEnumerable<string> kinds)
    {
        try { return kinds.Any(data.Contains); }
        catch (Exception) { return false; }
    }

    /// <summary>What <paramref name="read"/> makes of what was dropped; null when it cannot be read, which the person is told. The program it is from waits until then.</summary>
    public static async Task<T?> Dropped<T>(DragEventArgs e, ISystemEffects effects, Func<DataPackageView, Task<T?>> read) where T : class
    {
        var (data, held) = (e.DataView, e.GetDeferral());
        try { return await effects.Bring(() => read(data)); }
        finally { held.Complete(); }
    }
}
