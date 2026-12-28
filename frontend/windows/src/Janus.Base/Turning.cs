namespace Janus.Base;

/// <summary>What a switch goes to when a turn of it could not be saved: how it was last saved, not the other way than the person turned it, for they turn it again while the first is on its way.</summary>
public sealed class Turning(bool saved)
{
    private int asked, landed, open;

    /// <summary>The person turned it to <paramref name="on"/>, which <paramref name="keep"/> saves. How it is saved once all their turns are answered; null while a later one is on its way.</summary>
    public async Task<bool?> Turn(bool on, Func<bool, Task<bool>> keep)
    {
        var n = ++asked;
        open++;
        try
        {
            if (await keep(on) && n > landed) (saved, landed) = (on, n);
        }
        finally { open--; }
        return open == 0 ? saved : null;
    }
}
