using Janus.Platform;
using Janus.Shell;

namespace Janus.Driver;

/// <summary>The effects of an app a test drives: nothing reaches the browser, File Explorer or the clipboard of the machine. What the app would have opened, shown
/// or copied is kept for `state`.</summary>
public sealed class DriverEffects : ISystemEffects
{
    public List<Uri> Opened { get; } = [];
    public List<string> Revealed { get; } = [];
    public List<string> Files { get; } = [];
    public string? Copied { get; private set; }
    /// <summary>The last question the app asked since the test said what it answers: no, until it says yes.</summary>
    public Question? Asked { get; private set; }
    /// <summary>The folder the person would have picked (`pick-folder`); several with `|` between them where more than one is taken.</summary>
    public string? Folder { get; set; }
    /// <summary>The file the person would have picked (`pick-file`), or several as above.</summary>
    public string? File { get; set; }

    public bool Answer
    {
        get;
        set => (field, Asked) = (value, null);
    }

    public void Open(Uri address) => Opened.Add(address);
    /// <summary>Whether this machine is taken to have Obsidian (`obsidian yes`).</summary>
    public bool Obsidian { get; set; }

    public bool OpenInObsidian(Uri address)
    {
        if (Obsidian) Opened.Add(address);
        return Obsidian;
    }


    public bool OpenFile(string path)
    {
        Files.Add(path);
        return true;
    }

    public void Reveal(string path) => Revealed.Add(path);
    public void LetInFront() { }
    /// <summary>Whether another program is taken to hold the clipboard (`clipboard busy`).</summary>
    public bool Busy { get; set; }

    public Task<bool> Copy(string text)
    {
        if (Busy) throw System.Runtime.InteropServices.Marshal.GetExceptionForHR(unchecked((int)0x800401D0))!;
        Copied = text;
        return Task.FromResult(true);
    }

    public Task<string?> PickFolder() => Task.FromResult(Folder);
    public Task<IReadOnlyList<string>> PickInHome(bool folders) => Task.FromResult<IReadOnlyList<string>>((folders ? Folder : File)?.Split('|') ?? []);
    public Task<string?> PickFile(IReadOnlyList<string> types) => Task.FromResult(File);
    public Task<IReadOnlyList<string>> PickFiles(IReadOnlyList<string> types) => Task.FromResult<IReadOnlyList<string>>(File is { } file ? [file] : []);
    public Task<string?> PickSave(string name) => Task.FromResult(Folder is { } folder ? Path.Combine(folder, name) : null);

    /// <summary>What asks in the app's own dialog, for the test's keys to answer (`answer person`); null while the test answers in the person's place.</summary>
    public WindowsEffects? Dialogs { get; set; }

    public Task<bool> Ask(Question question)
    {
        Asked = question;
        return Dialogs?.Ask(question) ?? Task.FromResult(Answer);
    }
}
