using Janus.Base;
using Janus.Design;
using Janus.State;
using Janus.Wire;
using Microsoft.UI.Xaml.Controls;

namespace Janus.Overview;

/// <summary>A folder to type or pick, with what the server found there under it.</summary>
public sealed partial class FolderField : UserControl
{
    private static readonly TimeSpan Pause = TimeSpan.FromMilliseconds(250);

    private readonly AppStore store;
    private readonly TextField input;
    private readonly TextBlock says = Parts.Text("", Face.Note, Theme.Dim, wrap: true);
    private int looks;

    /// <summary>What the folder in it is; null while that is not known.</summary>
    public FolderFound? Found { get; private set; }

    /// <summary>Another folder is in it, or what it is came.</summary>
    public event Action? Changed;

    public string Path { get; private set; }

    public FolderField(AppStore store, string label, string path)
    {
        (this.store, Path) = (store, path);
        IsTabStop = false;
        input = new(label, path, Typed, @"C:\code\…", mono: true);
        Content = Parts.Column(5, Parts.Row(8, 0, input, Parts.Plain(L.Text("选择…"), Pick)), says);
        Look(TimeSpan.Zero);
    }

    private void Typed(string path)
    {
        Path = path;
        Look(Pause);
        Changed?.Invoke();
    }

    private async void Pick()
    {
        if (await store.Services.Effects.PickFolder() is not { } picked) return;
        input.Show(picked);
        Typed(picked);
    }

    private async void Look(TimeSpan after)
    {
        var mine = ++looks;
        await Task.Delay(after);
        if (mine != looks) return;
        var found = Path.Trim().Length == 0 ? null : await store.Inspect(Path);
        if (mine != looks) return;
        Found = found;
        var gone = found is { Exists: false };
        (says.Text, says.Foreground, input.Invalid) = (found?.Text ?? "", gone ? Theme.Del : Theme.Dim, gone);
        says.Visibility = says.Text.Length == 0 ? Microsoft.UI.Xaml.Visibility.Collapsed : Microsoft.UI.Xaml.Visibility.Visible;
        Changed?.Invoke();
    }
}
