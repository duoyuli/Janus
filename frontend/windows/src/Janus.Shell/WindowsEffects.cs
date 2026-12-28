using System.Diagnostics;
using System.Runtime.InteropServices;
using Janus.Base;
using Janus.Design;
using Janus.Platform;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.Windows.Storage.Pickers;
using Windows.ApplicationModel.DataTransfer;

namespace Janus.Shell;

/// <summary>What the app does outside its windows, done.</summary>
public sealed partial class WindowsEffects : ISystemEffects
{
    /// <summary>The window its dialogs are over, once there is one.</summary>
    public Window? Window { get; set; }

    public void Open(Uri address)
    {
        // Only what a browser or a document's own app opens; never a program an address names.
        if (address.Scheme is not ("http" or "https" or "mailto")) return;
        using var _ = Process.Start(new ProcessStartInfo(address.AbsoluteUri) { UseShellExecute = true });
    }

    public bool OpenFile(string path)
    {
        if (!OwnApp.Opens(path) || !File.Exists(path)) return false;
        try
        {
            using var _ = Process.Start(new ProcessStartInfo(path) { UseShellExecute = true });
            return true;
        }
        // Windows asked which app, and the person closed that: they know.
        catch (System.ComponentModel.Win32Exception e) { return e.NativeErrorCode == Cancelled; }
    }

    /// <summary>`ERROR_CANCELLED`.</summary>
    private const int Cancelled = 1223;

    public bool OpenInObsidian(Uri address)
    {
        // What it registers for its addresses as it is installed: without it Windows would offer the store.
        using var command = Microsoft.Win32.Registry.ClassesRoot.OpenSubKey(@"obsidian\shell\open\command");
        if (address.Scheme != "obsidian" || command is null) return false;
        // As it was written: a `Uri` puts a slash after `open`.
        using var _ = Process.Start(new ProcessStartInfo(address.OriginalString) { UseShellExecute = true });
        return true;
    }

    public void LetInFront() => AllowSetForegroundWindow(Anyone);

    /// <summary>`ASFW_ANY`: which program it will be is Git's to say.</summary>
    private const uint Anyone = uint.MaxValue;

    [LibraryImport("user32")]
    [return: MarshalAs(UnmanagedType.Bool)]
    private static partial bool AllowSetForegroundWindow(uint process);

    public void Reveal(string path)
    {
        var start = new ProcessStartInfo("explorer.exe") { UseShellExecute = false };
        start.ArgumentList.Add(Directory.Exists(path) ? path : $"/select,{path}");
        using var _ = Process.Start(start);
    }

    public Task<bool> Copy(string text)
    {
        var what = new DataPackage();
        what.SetText(text);
        Clipboard.SetContent(what);
        // Until then it is asked of this app when it is pasted, and gone once the app is.
        try { Clipboard.Flush(); }
        catch (COMException) { /* It is there for as long as the app runs. */ }
        return Task.FromResult(true);
    }

    // The pickers of the Windows App SDK: those of `Windows.Storage.Pickers` throw in an app run as administrator.

    public async Task<string?> PickFolder()
    {
        if (Window is null) return null;
        var picker = new FolderPicker(Window.AppWindow.Id) { SuggestedStartLocation = PickerLocationId.ComputerFolder };
        return (await picker.PickSingleFolderAsync())?.Path;
    }

    public Task<IReadOnlyList<string>> PickInHome(bool folders) =>
        Task.FromResult(Window is null ? [] : OpenDialog.Pick(WinRT.Interop.WindowNative.GetWindowHandle(Window), Environment.GetFolderPath(Environment.SpecialFolder.UserProfile), folders));

    public async Task<string?> PickFile(IReadOnlyList<string> types) => Files(types) is { } picker ? (await picker.PickSingleFileAsync())?.Path : null;

    public async Task<IReadOnlyList<string>> PickFiles(IReadOnlyList<string> types) => Files(types) is { } picker ? [.. (await picker.PickMultipleFilesAsync()).Select(f => f.Path)] : [];

    private FileOpenPicker? Files(IReadOnlyList<string> types)
    {
        if (Window is null) return null;
        var picker = new FileOpenPicker(Window.AppWindow.Id) { SuggestedStartLocation = PickerLocationId.ComputerFolder };
        foreach (var type in types) picker.FileTypeFilter.Add(type);
        return picker;
    }

    public async Task<string?> PickSave(string name)
    {
        if (Window is null) return null;
        var type = Path.GetExtension(name);
        var picker = new FileSavePicker(Window.AppWindow.Id) { SuggestedStartLocation = PickerLocationId.DocumentsLibrary, SuggestedFileName = Path.GetFileNameWithoutExtension(name) };
        picker.FileTypeChoices.Add(type.TrimStart('.').ToUpperInvariant(), [type]);
        return (await picker.PickSaveFileAsync())?.Path;
    }

    /// <summary>A question is open: Windows shows one at a time.</summary>
    private bool asking;

    public async Task<bool> Ask(Question question)
    {
        if (asking || Window?.Content is not FrameworkElement { XamlRoot: { } over } page) return false;
        var said = Parts.Column(12, Parts.Text(question.Text, wrap: true));
        foreach (var warning in question.Warnings) said.Children.Add(Parts.Text(warning, color: Theme.Del, wrap: true));
        var never = question.NeverAgain is null ? null : new CheckBox { Content = L.Text("不再提醒") };
        if (never is not null) said.Children.Add(never);
        var dialog = new ContentDialog
        {
            XamlRoot = over, RequestedTheme = page.ActualTheme, Title = question.Title, Content = new ScrollViewer { Content = said },
            PrimaryButtonText = question.Yes, CloseButtonText = question.No ?? L.Text("取消"), DefaultButton = ContentDialogButton.Close,
        };
        asking = true;
        try
        {
            if (await dialog.ShowAsync() != ContentDialogResult.Primary) return false;
        }
        finally
        {
            asking = false;
        }
        if (never?.IsChecked == true) question.NeverAgain?.Invoke();
        return true;
    }
}
