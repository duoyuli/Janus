using Janus.Base;
using Microsoft.UI.Windowing;
using Microsoft.UI.Xaml;
using Windows.Graphics;

namespace Janus.Design;

/// <summary>Keeps where the person leaves a window of one kind (`key`), and puts the next one there.</summary>
public sealed class WindowMemory
{
    private readonly AppWindow window;
    private readonly Defaults defaults;
    private readonly string key;
    private readonly DispatcherTimer still = new() { Interval = TimeSpan.FromMilliseconds(400) };
    private WindowPlace? place;
    /// <summary>It filled the screen, and does again once it is shown.</summary>
    private bool fills;

    /// <param name="usual">How large it is before the person made it another size, in the screen's pixels.</param>
    /// <param name="least">What the person can make it no smaller than, but for a screen that is smaller still.</param>
    /// <param name="beside">How far from the kept place, for a window whose like is there already.</param>
    /// <param name="putAway">It is not shown yet: to fill the screen it waits until it is, for that alone would show it.</param>
    public WindowMemory(Window of, Defaults defaults, string key, SizeInt32 usual, SizeInt32 least, int beside = 0, bool putAway = false)
    {
        (window, this.defaults, this.key) = (of.AppWindow, defaults, key);
        var kept = WindowPlace.Read(defaults, key);
        // The first time it is where Windows puts it, a step further down than the last window of any app, which may be past the edge.
        var asked = kept?.Beside(beside) ?? new(window.Position.X, window.Position.Y, usual.Width, usual.Height, Dpi.Of(window));
        var screen = DisplayArea.GetFromRect(new(asked.X, asked.Y, asked.Width, asked.Height), DisplayAreaFallback.Nearest);
        var free = screen.WorkArea;
        place = asked.At(Dpi.Of(screen)).Within(new(free.X, free.Y, free.Width, free.Height));
        if (window.Presenter is OverlappedPresenter presenter)
            (presenter.PreferredMinimumWidth, presenter.PreferredMinimumHeight) = (Math.Min(least.Width, free.Width), Math.Min(least.Height, free.Height));
        // Moved to a screen of another scale, Windows gives it another size: so it is moved first.
        window.Move(new(place.X, place.Y));
        window.MoveAndResize(new(place.X, place.Y, place.Width, place.Height));
        fills = beside == 0 && kept is { Filled: true };
        if (fills && !putAway) Fill();
        // Moved with the mouse it changes many times a second: kept once it stays.
        still.Tick += (_, _) => Keep();
        window.Changed += (_, e) =>
        {
            if (fills && e.DidVisibilityChange && window.IsVisible) Fill();
            if (!e.DidPositionChange && !e.DidSizeChange && !e.DidPresenterChange) return;
            still.Stop();
            still.Start();
        };
        of.Closed += (_, _) => Settle();
    }

    private void Fill()
    {
        fills = false;
        (window.Presenter as OverlappedPresenter)?.Maximize();
    }

    /// <summary>The window goes now: what changed a moment ago is kept without waiting.</summary>
    public void Settle()
    {
        if (still.IsEnabled) Keep();
    }

    /// <summary>What it is now. One that fills the screen goes back to what it was before, and one out of sight is as it was.</summary>
    private void Keep()
    {
        still.Stop();
        var now = new WindowPlace(window.Position.X, window.Position.Y, window.Size.Width, window.Size.Height, Dpi.Of(window));
        place = (window.Presenter as OverlappedPresenter)?.State switch
        {
            OverlappedPresenterState.Restored => now with { Filled = fills },
            OverlappedPresenterState.Maximized => (place ?? now) with { Filled = true },
            _ => place,
        };
        place?.Keep(defaults, key);
    }
}
