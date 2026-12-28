using System.Runtime.InteropServices;
using System.Runtime.InteropServices.Marshalling;

namespace Janus.Shell;

/// <summary>Windows' dialog for opening, asked directly: the pickers of `Windows.Storage.Pickers` take one folder at a time and start where they were.</summary>
internal static partial class OpenDialog
{
    /// <summary>Let the person pick folders, or files, starting at <paramref name="start"/>; none when they do not.</summary>
    public static IReadOnlyList<string> Pick(nint over, string start, bool folders)
    {
        Marshal.ThrowExceptionForHR(CoCreateInstance(new("DC1C5A9C-E88A-4DDE-A5A1-60F82A20AEF7"), 0, InProcess, typeof(IFileOpenDialog).GUID, out var dialog));
        dialog.GetOptions(out var options);
        dialog.SetOptions(options | Options.Several | Options.OnDisk | Options.LinksThemselves | (folders ? Options.Folders : Options.Exists));
        dialog.SetFolder(At(start));
        // Hidden, and Windows shows it no more when asked to (`FOS_FORCESHOWHIDDEN`): it is a place down the side instead, under Janus.
        if (Path.Combine(start, "AppData") is var hidden && Directory.Exists(hidden)) dialog.AddPlace(At(hidden), First);
        var ended = dialog.Show(over);
        if (ended == Cancelled) return [];
        Marshal.ThrowExceptionForHR(ended);
        dialog.GetResults(out var picked);
        picked.GetCount(out var count);
        var paths = new string[count];
        for (var i = 0u; i < count; i++)
        {
            picked.GetItemAt(i, out var item);
            item.GetDisplayName(PathOnDisk, out paths[i]);
        }
        return paths;
    }

    private static IShellItem At(string path)
    {
        Marshal.ThrowExceptionForHR(SHCreateItemFromParsingName(path, 0, typeof(IShellItem).GUID, out var item));
        return item;
    }

    /// <summary>`FDAP_TOP`.</summary>
    private const int First = 1;
    /// <summary>`CLSCTX_INPROC_SERVER`.</summary>
    private const uint InProcess = 1;
    /// <summary>`HRESULT_FROM_WIN32(ERROR_CANCELLED)`.</summary>
    private const int Cancelled = unchecked((int)0x800704C7);
    /// <summary>`SIGDN_FILESYSPATH`.</summary>
    private const uint PathOnDisk = 0x80058000;

    /// <summary>`FILEOPENDIALOGOPTIONS`.</summary>
    [Flags]
    internal enum Options : uint
    {
        Folders = 0x20,
        OnDisk = 0x40,
        Several = 0x200,
        Exists = 0x1000,
        LinksThemselves = 0x100000,
    }

    [LibraryImport("ole32")]
    private static partial int CoCreateInstance(in Guid of, nint outer, uint where, in Guid as_, out IFileOpenDialog made);

    [LibraryImport("shell32", StringMarshalling = StringMarshalling.Utf16)]
    private static partial int SHCreateItemFromParsingName(string path, nint context, in Guid as_, out IShellItem item);

    // Each method is at its place in the table Windows calls through: those not called here hold theirs.

    [GeneratedComInterface, Guid("D57C7288-D4AD-4768-BE02-9D969532D960")]
    internal partial interface IFileOpenDialog
    {
        [PreserveSig]
        int Show(nint over);
        void SetFileTypes();
        void SetFileTypeIndex();
        void GetFileTypeIndex();
        void Advise();
        void Unadvise();
        void SetOptions(Options options);
        void GetOptions(out Options options);
        void SetDefaultFolder();
        void SetFolder(IShellItem folder);
        void GetFolder();
        void GetCurrentSelection();
        void SetFileName();
        void GetFileName();
        void SetTitle();
        void SetOkButtonLabel();
        void SetFileNameLabel();
        void GetResult();
        void AddPlace(IShellItem folder, int where);
        void SetDefaultExtension();
        void Close();
        void SetClientGuid();
        void ClearClientData();
        void SetFilter();
        void GetResults(out IShellItemArray picked);
    }

    [GeneratedComInterface, Guid("B63EA76D-1F85-456F-A19C-48159EFA858B")]
    internal partial interface IShellItemArray
    {
        void BindToHandler();
        void GetPropertyStore();
        void GetPropertyDescriptionList();
        void GetAttributes();
        void GetCount(out uint count);
        void GetItemAt(uint at, out IShellItem item);
    }

    [GeneratedComInterface(StringMarshalling = StringMarshalling.Utf16), Guid("43826D1E-E718-42EE-BC55-A1E261C37BFE")]
    internal partial interface IShellItem
    {
        void BindToHandler();
        void GetParent();
        void GetDisplayName(uint how, out string name);
    }
}
