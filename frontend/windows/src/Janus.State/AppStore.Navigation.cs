using Janus.Base;

namespace Janus.State;

/// <summary>Going between pages: the history 返回 and 前进 walk.</summary>
public sealed partial class AppStore
{
    /// <summary>Steps kept each way: enough for a session, never a growing list.</summary>
    internal const int HistoryLimit = 50;

    private readonly List<Screen> back = [], forward = [];

    /// <summary>The page the window shows.</summary>
    public Screen? Screen { get; private set => Set(ref field, value); }

    /// <summary>The app's window is the one the person works in: what it shows is seen.</summary>
    public bool InFront { get; set => Set(ref field, value); }

    /// <summary>The record the person has before them: its page, in the window they work in.</summary>
    public string? BeforeThePerson => InFront && !ShowingSettings && Screen is Screen.Record(var id, _) ? id : null;

    public IReadOnlyList<Screen> BackStack => back;
    public IReadOnlyList<Screen> ForwardStack => forward;
    public bool CanGoBack => Sheet is null && (ShowingSettings || back.Count > 0);
    public bool CanGoForward => Sheet is null && !ShowingSettings && forward.Count > 0;

    /// <summary>The one way to a page: every jump is a step 返回 can take back.</summary>
    public void Open(Screen to)
    {
        if (Screen is { } from && from != to)
        {
            back.Add(from);
            if (back.Count > HistoryLimit) back.RemoveAt(0);
            forward.Clear();
        }
        ShowingSettings = false;
        Present(to);
    }

    /// <summary>One step back through the pages; out of the settings, to the page they were opened from.</summary>
    public void GoBack()
    {
        if (ShowingSettings) ShowingSettings = false;
        else Step(back, forward);
    }

    public void GoForward()
    {
        if (!ShowingSettings) Step(forward, back);
    }

    private void Step(List<Screen> from, List<Screen> onto)
    {
        if (from.Count == 0) return;
        var to = from[^1];
        from.RemoveAt(from.Count - 1);
        if (Screen is { } here) onto.Add(here);
        Present(to);
    }

    /// <summary>A page is gone for good.</summary>
    internal event Action<Screen>? Left;

    /// <summary>A page that is gone (a deleted task, chat or project) leaves the history both ways; shown now, the window goes back a step, or to the start
    /// page.</summary>
    public void Leave(Screen gone)
    {
        Left?.Invoke(gone);
        Squeeze(back, gone);
        Squeeze(forward, gone);
        // A step to the page already shown goes nowhere.
        if (back.Count > 0 && back[^1] == Screen) back.RemoveAt(back.Count - 1);
        if (forward.Count > 0 && forward[^1] == Screen) forward.RemoveAt(forward.Count - 1);
        if (Screen != gone)
        {
            Tell(nameof(Screen));
            return;
        }
        var to = back.Count > 0 ? back[^1] : new Screen.Start(StartPlace.Anywhere);
        if (back.Count > 0) back.RemoveAt(back.Count - 1);
        Present(to);
    }

    /// <summary>A chat others joined is a task now, under the same id: the history names it so both ways, and its page is a task's.</summary>
    internal async Task BecameTask(string id)
    {
        var (chat, task) = (new Screen.Record(id, Owner.Solo), new Screen.Record(id, Owner.Run));
        foreach (var steps in new[] { back, forward })
            for (var i = 0; i < steps.Count; i++)
                if (steps[i] == chat) steps[i] = task;
        if (Screen == chat) Present(task);
        await LoadSidebar();
    }

    /// <summary>Take <paramref name="gone"/> out; two steps to the same page in a row are one.</summary>
    private static void Squeeze(List<Screen> steps, Screen gone)
    {
        var kept = new List<Screen>();
        foreach (var s in steps)
            if (s != gone && (kept.Count == 0 || kept[^1] != s)) kept.Add(s);
        steps.Clear();
        steps.AddRange(kept);
    }

    /// <summary>Show a page without touching the history.</summary>
    private void Present(Screen to) => Screen = to;
}
