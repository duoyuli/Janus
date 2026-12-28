namespace Janus.Platform;

/// <summary>What the app does outside its own windows. The app's own does it (`WindowsEffects`); the end-to-end driver's notes it instead, so
/// a test opens nothing on the machine it runs on.</summary>
public interface ISystemEffects
{
    /// <summary>Open a page in the browser, or a file in its app.</summary>
    void Open(Uri address);
    /// <summary>Show a file or a folder in File Explorer.</summary>
    void Reveal(string path);
    /// <summary>Put text on the clipboard.</summary>
    void Copy(string text);
    /// <summary>Let the person pick a folder; null when they do not.</summary>
    Task<string?> PickFolder();
    /// <summary>Let the person pick a file of one of <paramref name="types"/> (".png"); null when they do not.</summary>
    Task<string?> PickFile(IReadOnlyList<string> types);
    /// <summary>Ask something that needs a yes, over the page. Whether they said it.</summary>
    Task<bool> Ask(Question question);
}

/// <summary>A question asked before something that cannot be taken back.</summary>
public sealed record Question(string Title, string Text, string Yes);
