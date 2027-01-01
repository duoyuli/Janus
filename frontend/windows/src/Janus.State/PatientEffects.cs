using Janus.Base;
using Janus.Platform;

namespace Janus.State;

/// <summary><paramref name="inner"/>, with what Windows refuses told to the person (<paramref name="say"/>): nothing thrown gets to a click, which would end the app with what is written in it.
/// The clipboard is tried again for a second first: there is one, and another program (a clipboard manager, a remote desktop) may hold it for a moment.</summary>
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

    public void Open(Uri address)
    {
        // Nothing here opens it: a computer with no mail program, or none set for the web.
        try { inner.Open(address); }
        catch (Exception) { say(L.Text($"没打开 {address.OriginalString}：没有能打开它的程序，在 Windows 设置的「默认应用」里选一个")); }
    }

    public bool OpenFile(string path)
    {
        try { return inner.OpenFile(path); }
        catch (Exception) { return false; }
    }

    public bool OpenInObsidian(Uri address)
    {
        try { return inner.OpenInObsidian(address); }
        catch (Exception) { return false; }
    }

    public void LetInFront() => inner.LetInFront();

    public void Reveal(string path)
    {
        try { inner.Reveal(path); }
        catch (Exception) { say(L.Text("没能打开文件资源管理器")); }
    }

    public Task<string?> PickFolder() => Picked(inner.PickFolder, null);
    public Task<IReadOnlyList<string>> PickInHome(bool folders) => Picked(() => inner.PickInHome(folders), []);
    public Task<string?> PickFile(IReadOnlyList<string> types) => Picked(() => inner.PickFile(types), null);
    public Task<IReadOnlyList<string>> PickFiles(IReadOnlyList<string> types) => Picked(() => inner.PickFiles(types), []);
    public Task<string?> PickSave(string name) => Picked(() => inner.PickSave(name), null);

    private async Task<T> Picked<T>(Func<Task<T>> pick, T none)
    {
        try { return await pick(); }
        catch (Exception)
        {
            say(L.Text("没能打开选择文件的窗口，再试一次"));
            return none;
        }
    }

    public Diagrams? Diagrams { get; init; }

    public Task<bool> Ask(Question question) => inner.Ask(question);
}
