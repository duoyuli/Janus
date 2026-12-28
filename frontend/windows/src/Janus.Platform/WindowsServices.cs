using System.ComponentModel;
using System.Diagnostics;
using System.Globalization;
using System.Net;
using System.Net.Sockets;
using System.Runtime.InteropServices;
using System.Runtime.Versioning;
using System.Text;
using Microsoft.Win32.SafeHandles;

namespace Janus.Platform;

[SupportedOSPlatform("windows")]
public sealed partial class WindowsServices : IServices
{
    /// <summary>The byte the service locks, past anything the file holds so its pid can be read (`sys::lock`).</summary>
    private const long LockedByte = 1L << 32;
    private const int LockViolation = unchecked((int)0x80070021);

    public int? LockHolder(string pidFile)
    {
        try
        {
            using var file = new FileStream(pidFile, FileMode.Open, FileAccess.Read, FileShare.ReadWrite | FileShare.Delete);
            try
            {
                file.Lock(LockedByte, 1);
                file.Unlock(LockedByte, 1);
                return null;
            }
            catch (IOException e) when (e.HResult == LockViolation)
            {
                using var reader = new StreamReader(file);
                return int.TryParse(reader.ReadToEnd().Trim(), NumberStyles.None, CultureInfo.InvariantCulture, out var pid) ? pid : null;
            }
        }
        catch (Exception e) when (e is IOException or UnauthorizedAccessException)
        {
            return null;
        }
    }

    public void End(int pid)
    {
        try
        {
            using var process = Process.GetProcessById(pid);
            process.Kill();
        }
        catch (Exception e) when (e is ArgumentException or InvalidOperationException or Win32Exception)
        {
            // Gone already, or not this account's to end: who holds the lock is asked again after this.
        }
    }

    public IRunning? Find(int pid, long since)
    {
        const uint terminate = 0x1, queryLimited = 0x1000, synchronize = 0x100000;
        var process = OpenProcess(terminate | queryLimited | synchronize, false, pid);
        if (process.IsInvalid)
        {
            process.Dispose();
            return null;
        }
        var found = new Running(process, pid);
        return found.Since == since && !found.Ended ? found : null;
    }

    public int? Free(IPAddress host, int port)
    {
        using var listener = new TcpListener(host, port) { ExclusiveAddressUse = true };
        try
        {
            listener.Start();
            return ((IPEndPoint)listener.LocalEndpoint).Port;
        }
        catch (SocketException)
        {
            return null;
        }
    }

    /// <summary>The system's own call, as `Process` cannot hand a program a file to write to: through a pipe of the app's, a service that
    /// outlives the app (it crashed, or was ended) would fail at its next line. Only the log and the empty input are handed
    /// down, and it has no console window.</summary>
    public IRunning Start(string program, IReadOnlyDictionary<string, string> environment, string log)
    {
        Directory.CreateDirectory(Path.GetDirectoryName(log)!);
        using var output = Appending(log);
        using var input = File.OpenHandle("NUL", FileMode.Open, FileAccess.Read, FileShare.ReadWrite);
        return Launch(program, environment, input, output);
    }

    private static SafeFileHandle Appending(string log)
    {
        const uint fileAppendData = 0x4, synchronize = 0x100000, shareAll = 0x7, openAlways = 4;
        var handle = CreateFile(log, fileAppendData | synchronize, shareAll, 0, openAlways, 0, 0);
        return handle.IsInvalid ? throw new Win32Exception(Marshal.GetLastPInvokeError()) : handle;
    }

    private static unsafe Running Launch(string program, IReadOnlyDictionary<string, string> environment, SafeFileHandle input, SafeFileHandle output)
    {
        const uint handleFlagInherit = 1, extendedStartupInfo = 0x80000, unicodeEnvironment = 0x400, noWindow = 0x8000000, useStdHandles = 0x100;
        const nint attributeHandleList = 0x20002;
        nint* handles = stackalloc nint[2] { input.DangerousGetHandle(), output.DangerousGetHandle() };
        Check(SetHandleInformation(input, handleFlagInherit, handleFlagInherit));
        Check(SetHandleInformation(output, handleFlagInherit, handleFlagInherit));
        nint size = 0;
        InitializeProcThreadAttributeList(0, 1, 0, ref size);
        var attributes = Marshal.AllocHGlobal(size);
        try
        {
            Check(InitializeProcThreadAttributeList(attributes, 1, 0, ref size));
            try
            {
                Check(UpdateProcThreadAttribute(attributes, 0, attributeHandleList, handles, 2 * sizeof(nint), 0, 0));
                var startup = new StartupInfoEx
                {
                    Size = sizeof(StartupInfoEx), Flags = useStdHandles, Input = handles[0], Output = handles[1], Error = handles[1], Attributes = attributes,
                };
                var line = $"\"{program}\"\0".ToCharArray();
                var home = Environment.GetFolderPath(Environment.SpecialFolder.UserProfile);
                ProcessInformation made;
                fixed (char* command = line)
                fixed (char* block = Block(environment))
                {
                    Check(CreateProcess(program, command, 0, 0, true, extendedStartupInfo | unicodeEnvironment | noWindow, block, home, &startup, &made));
                }
                CloseHandle(made.Thread);
                return new Running(new SafeProcessHandle(made.Process, ownsHandle: true), made.ProcessId);
            }
            finally
            {
                DeleteProcThreadAttributeList(attributes);
            }
        }
        finally
        {
            Marshal.FreeHGlobal(attributes);
        }
    }

    /// <summary>Variables as the system takes them: `name=value`, sorted by name whatever its case, each ended by a zero and all by another.</summary>
    internal static string Block(IReadOnlyDictionary<string, string> environment)
    {
        var block = new StringBuilder();
        foreach (var (name, value) in environment.OrderBy(v => v.Key, StringComparer.OrdinalIgnoreCase)) block.Append(name).Append('=').Append(value).Append('\0');
        return block.Append('\0').ToString();
    }

    private static void Check(bool worked)
    {
        if (!worked) throw new Win32Exception(Marshal.GetLastPInvokeError());
    }

    private sealed class Running : IRunning
    {
        private readonly SafeProcessHandle process;
        private readonly TaskCompletionSource<int> ending = new(TaskCreationOptions.RunContinuationsAsynchronously);

        public Running(SafeProcessHandle process, int pid)
        {
            this.process = process;
            Pid = pid;
            var ended = new ManualResetEvent(false) { SafeWaitHandle = new(process.DangerousGetHandle(), ownsHandle: false) };
            ThreadPool.RegisterWaitForSingleObject(ended, (_, _) =>
            {
                ending.TrySetResult(GetExitCodeProcess(process, out var code) ? unchecked((int)code) : -1);
            }, null, Timeout.Infinite, executeOnlyOnce: true);
        }

        public int Pid { get; }
        public long Since => GetProcessTimes(process, out var began, out _, out _, out _) ? began : 0;
        public bool Ended => WaitForSingleObject(process, 0) == 0;
        public Task<int> Ending => ending.Task;

        public void End()
        {
            if (Ended) return;
            // The service alone, never by a job object of the app's: what it opened for the person (an app, while it works the computer) stays open.
            TerminateProcess(process, 0);
            _ = WaitForSingleObject(process, 5000);
        }
    }

    [StructLayout(LayoutKind.Sequential)]
    private struct StartupInfoEx
    {
        public int Size;
        public nint Reserved, Desktop, Title;
        public uint X, Y, Width, Height, Columns, Rows, Fill, Flags;
        public ushort Show, ReservedSize;
        public nint ReservedBytes, Input, Output, Error, Attributes;
    }

    [StructLayout(LayoutKind.Sequential)]
    private struct ProcessInformation
    {
        public nint Process, Thread;
        public int ProcessId, ThreadId;
    }

    [LibraryImport("kernel32", EntryPoint = "CreateFileW", SetLastError = true, StringMarshalling = StringMarshalling.Utf16)]
    private static partial SafeFileHandle CreateFile(string name, uint access, uint share, nint security, uint how, uint flags, nint template);

    [LibraryImport("kernel32", SetLastError = true)]
    [return: MarshalAs(UnmanagedType.Bool)]
    private static partial bool SetHandleInformation(SafeFileHandle handle, uint mask, uint flags);

    [LibraryImport("kernel32", SetLastError = true)]
    [return: MarshalAs(UnmanagedType.Bool)]
    private static partial bool InitializeProcThreadAttributeList(nint list, int count, uint flags, ref nint size);

    [LibraryImport("kernel32", SetLastError = true)]
    [return: MarshalAs(UnmanagedType.Bool)]
    private static unsafe partial bool UpdateProcThreadAttribute(nint list, uint flags, nint attribute, nint* value, nint size, nint previous, nint returned);

    [LibraryImport("kernel32")]
    private static partial void DeleteProcThreadAttributeList(nint list);

    [LibraryImport("kernel32", EntryPoint = "CreateProcessW", SetLastError = true, StringMarshalling = StringMarshalling.Utf16)]
    [return: MarshalAs(UnmanagedType.Bool)]
    private static unsafe partial bool CreateProcess(string program, char* command, nint process, nint thread, [MarshalAs(UnmanagedType.Bool)] bool inherit, uint flags,
        char* environment, string folder, StartupInfoEx* startup, ProcessInformation* made);

    [LibraryImport("kernel32")]
    [return: MarshalAs(UnmanagedType.Bool)]
    private static partial bool CloseHandle(nint handle);

    [LibraryImport("kernel32")]
    [return: MarshalAs(UnmanagedType.Bool)]
    private static partial bool GetExitCodeProcess(SafeProcessHandle process, out uint code);

    [LibraryImport("kernel32")]
    private static partial SafeProcessHandle OpenProcess(uint access, [MarshalAs(UnmanagedType.Bool)] bool inherit, int pid);

    [LibraryImport("kernel32")]
    [return: MarshalAs(UnmanagedType.Bool)]
    private static partial bool GetProcessTimes(SafeProcessHandle process, out long began, out long ended, out long kernel, out long user);

    [LibraryImport("kernel32")]
    private static partial uint WaitForSingleObject(SafeProcessHandle process, uint milliseconds);

    [LibraryImport("kernel32")]
    [return: MarshalAs(UnmanagedType.Bool)]
    private static partial bool TerminateProcess(SafeProcessHandle process, uint code);
}
