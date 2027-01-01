namespace Janus.Base;

/// <summary>Where the caret is in <paramref name="Text"/>, counted as the field and the server do (UTF-16). It is of that text only: once the draft is another, it says
/// nothing.</summary>
public sealed record Caret(string Text, int At)
{
    /// <summary>What of <paramref name="draft"/> is before the caret and what after it; all of it before where nothing says where it is.</summary>
    public static (string Before, string After) Cut(string draft, Caret? caret)
    {
        if (caret is null || caret.Text != draft) return (draft, "");
        var at = Math.Clamp(caret.At, 0, draft.Length);
        return (draft[..at], draft[at..]);
    }
}
