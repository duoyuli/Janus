namespace Janus.Base;

/// <summary>Which key sends what is typed in a composer: Enter, with Shift for a new line, or Ctrl+Enter, with Enter for a new line.</summary>
public enum SendKey { Enter, ControlEnter }

/// <summary>What is typed in a field, beside the draft it is of. An input method shows its letters in the field while it composes and puts the words in their place in the end: until then they are
/// not the draft, nothing is written into the field, for that loses what is being composed, and nothing is sent.</summary>
public sealed class Typing
{
    private string? held;

    public bool Composing { get; private set; }

    /// <summary>What is written so far, as both sides know it.</summary>
    public string Draft { get; private set; } = "";

    public void Began() => Composing = true;

    /// <summary>The composition is over and the field shows <paramref name="shown"/>: the draft now. What the app wanted to write meanwhile comes before
    /// what was typed.</summary>
    public string Ended(string shown)
    {
        Composing = false;
        var before = held;
        held = null;
        return Draft = string.IsNullOrEmpty(before) ? shown : shown.Length == 0 ? before : $"{before}\n{shown}";
    }

    /// <summary>The field shows <paramref name="shown"/>. Whether that is a new draft: not while it is half composed.</summary>
    public bool Typed(string shown)
    {
        if (Composing || shown == Draft) return false;
        Draft = shown;
        return true;
    }

    /// <summary>Ctrl with Enter or Backspace answers what is asked rather than edits: with nothing in the field (<paramref name="shown"/>) as the key goes down. One <paramref name="held"/> since
    /// before comes again and again, and began while there was something to delete, or answered already.</summary>
    public bool Answers(string shown, bool control, bool held) => control && !held && !Composing && shown.Length == 0;

    /// <summary>The app has <paramref name="wanted"/> as the draft. Whether the field is to be written over with it now.</summary>
    public bool Write(string wanted)
    {
        if (wanted == Draft) return false;
        if (Composing)
        {
            held = wanted;
            return false;
        }
        Draft = wanted;
        return true;
    }

    /// <summary>Whether Enter, with these keys held, sends.</summary>
    public bool Sends(SendKey key, bool shift, bool control) => !Composing && (control || key == SendKey.Enter && !shift);
}
