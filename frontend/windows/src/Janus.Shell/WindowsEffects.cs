using System.Diagnostics;
using Janus.Base;
using Janus.Platform;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Windows.ApplicationModel.DataTransfer;
using Windows.Storage.Pickers;

namespace Janus.Shell;

/// <summary>What the app does outside its windows, done.</summary>
public sealed class WindowsEffects : ISystemEffects
{
    /// <summary>The window its dialogs are over, once there is one.</summary>
    public Window? Window { get; set; }

    public void Open(Uri address)
    {
        // Only what a browser or a document's own app opens; never a program an address names.
        if (address.Scheme is not ("http" or "https" or "mailto")) return;
        using var _ = Process.Start(new ProcessStartInfo(address.AbsoluteUri) { UseShellExecute = true });
    }

    public void Reveal(string path)
    {
        var start = new ProcessStartInfo("explorer.exe") { UseShellExecute = false };
        start.ArgumentList.Add(Directory.Exists(path) ? path : $"/select,{path}");
        using var _ = Process.Start(start);
    }

    public void Copy(string text)
    {
        var what = new DataPackage();
        what.SetText(text);
        Clipboard.SetContent(what);
    }

    public async Task<string?> PickFolder()
    {
        if (Window is null) return null;
        var picker = new FolderPicker { SuggestedStartLocation = PickerLocationId.ComputerFolder };
        picker.FileTypeFilter.Add("*");
        WinRT.Interop.InitializeWithWindow.Initialize(picker, WinRT.Interop.WindowNative.GetWindowHandle(Window));
        return (await picker.PickSingleFolderAsync())?.Path;
    }

    public async Task<string?> PickFile(IReadOnlyList<string> types)
    {
        if (Window is null) return null;
        var picker = new FileOpenPicker { SuggestedStartLocation = PickerLocationId.ComputerFolder };
        foreach (var type in types) picker.FileTypeFilter.Add(type);
        WinRT.Interop.InitializeWithWindow.Initialize(picker, WinRT.Interop.WindowNative.GetWindowHandle(Window));
        return (await picker.PickSingleFileAsync())?.Path;
    }

    public async Task<bool> Ask(Question question)
    {
        if (Window?.Content is not FrameworkElement { XamlRoot: { } over } page) return false;
        var dialog = new ContentDialog
        {
            XamlRoot = over, RequestedTheme = page.ActualTheme, Title = question.Title, Content = new TextBlock { Text = question.Text, TextWrapping = TextWrapping.Wrap },
            PrimaryButtonText = question.Yes, CloseButtonText = L.Text("取消"), DefaultButton = ContentDialogButton.Close,
        };
        return await dialog.ShowAsync() == ContentDialogResult.Primary;
    }
}
