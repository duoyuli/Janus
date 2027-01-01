namespace Janus.Platform;

/// <summary>What the app does outside its own windows. The app's own does it (`WindowsEffects`); the end-to-end driver's notes it instead, so
/// a test opens nothing on the machine it runs on.</summary>
public interface ISystemEffects
{
    /// <summary>Open a page in the browser.</summary>
    void Open(Uri address);
    /// <summary>Open a file in the app Windows has for its kind; false when it did not open, as where that would run it (<see cref="OwnApp"/>) or no app has the kind.</summary>
    bool OpenFile(string path);
    /// <summary>Open a file in Obsidian, by the address it takes one with; false where it is not installed.</summary>
    bool OpenInObsidian(Uri address);
    /// <summary>Let a window another program opens for what the person just clicked come in front of the app's.</summary>
    void LetInFront();
    /// <summary>Show a file or a folder in File Explorer.</summary>
    void Reveal(string path);
    /// <summary>Put text on the clipboard; whether it is there.</summary>
    Task<bool> Copy(string text);
    /// <summary>What <paramref name="read"/> makes of what another program put on the clipboard or dropped; null when there is nothing in it for the app, or it cannot be read.</summary>
    Task<T?> Bring<T>(Func<Task<T?>> read) where T : class => read();
    /// <summary>Let the person pick a folder; null when they do not.</summary>
    Task<string?> PickFolder();
    /// <summary>Let the person pick folders, or files, of their own folder, hidden ones among them; none when they do not.</summary>
    Task<IReadOnlyList<string>> PickInHome(bool folders);
    /// <summary>Let the person pick a file of one of <paramref name="types"/> (".png"); null when they do not.</summary>
    Task<string?> PickFile(IReadOnlyList<string> types);
    /// <summary>Let the person pick files of <paramref name="types"/>; none when they do not.</summary>
    Task<IReadOnlyList<string>> PickFiles(IReadOnlyList<string> types);
    /// <summary>Let the person say where to save a file called <paramref name="name"/>; null when they do not.</summary>
    Task<string?> PickSave(string name);
    /// <summary>Draws the diagrams in what agents write; null where nothing does, and they stay as they are written.</summary>
    Diagrams? Diagrams => null;
    /// <summary>Ask something that needs a yes, over the page. Whether they said it.</summary>
    Task<bool> Ask(Question question);
}

/// <summary>A question asked before something that cannot be taken back.</summary>
public sealed record Question(string Title, string Text, string Yes)
{
    /// <summary>What a no is called; 「取消」 unless it says otherwise.</summary>
    public string? No { get; init; }
    /// <summary>What to look at twice before a yes: each stands out under the text.</summary>
    public IReadOnlyList<string> Warnings { get; init; } = [];
    /// <summary>Offers 「不再提醒」: done when the person says yes with it ticked.</summary>
    public Action? NeverAgain { get; init; }
}
