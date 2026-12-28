using Janus.Base;
using Janus.Platform;

namespace Janus.State;

/// <summary><paramref name="inner"/>, where the clipboard is concerned: Windows has one, and another program (a clipboard manager, a remote desktop) may hold it for a moment. It is tried
/// again for a second; then the person is told (<paramref name="say"/>). Nothing thrown gets to a click, which would end the app with what is written in it.</summary>
public sealed class PatientEffects(ISystemEffects inner, Action<string> say) : ISystemEffects
{
    /// <summary>How often it is tried, and how long it waits between.</summary>
    private const int Tries = 10;
    internal TimeSpan Pause { get; init; } = TimeSpan.FromMilliseconds(100);

    public async Task<bool> Copy(string text)
    {
        if (await Often(() => inner.Copy(text)) is (true, var copied)) return copied;
        say(L.Text("没复制上：剪贴板正被别的程序占用，稍后再试"));
        return false;
    }

    public async Task<T?> Bring<T>(Func<Task<T?>> read) where T : class
    {
        if (await Often(read) is (true, var brought)) return brought;
        say(L.Text("没读到内容：剪贴板正被占用，或提供内容的程序没有响应，再试一次"));
        return null;
    }

    private async Task<(bool Done, T? With)> Often<T>(Func<Task<T?>> act)
    {
        for (var left = Tries; ; left--)
        {
            try { return (true, await act()); }
            // What another program hands over fails in ways of its own: whichever it is, it was not had.
            catch (Exception) when (left > 1) { await Task.Delay(Pause); }
            catch (Exception) { return (false, default); }
        }
    }

    public void Open(Uri address) => inner.Open(address);
    public bool OpenFile(string path) => inner.OpenFile(path);
    public bool OpenInObsidian(Uri address) => inner.OpenInObsidian(address);
    public void LetInFront() => inner.LetInFront();
    public void Reveal(string path) => inner.Reveal(path);
    public Task<string?> PickFolder() => inner.PickFolder();
    public Task<IReadOnlyList<string>> PickInHome(bool folders) => inner.PickInHome(folders);
    public Task<string?> PickFile(IReadOnlyList<string> types) => inner.PickFile(types);
    public Task<IReadOnlyList<string>> PickFiles(IReadOnlyList<string> types) => inner.PickFiles(types);
    public Task<string?> PickSave(string name) => inner.PickSave(name);
    public Task<bool> Ask(Question question) => inner.Ask(question);
}
