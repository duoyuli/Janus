using Microsoft.UI.Xaml;

namespace Janus.Design;

/// <summary>Whoever is told that a part of a window could not be drawn: the application.</summary>
public interface IDrawingWatch
{
    void CouldNotDraw(string part, Exception why);
    /// <summary>It was drawn again after that.</summary>
    void Drew(string part);
}

/// <summary>Draws <paramref name="part"/> where nothing else catches what goes wrong: an exception in a callback of the dispatcher ends the app and never reaches
/// `Application.UnhandledException`, so nothing would be written or said.</summary>
public sealed class Drawing(object part)
{
    private bool failed;

    public void Do(Action draw)
    {
        if (Application.Current is not IDrawingWatch watch)
        {
            draw();
            return;
        }
        var name = part.GetType().Name;
        try
        {
            draw();
        }
        catch (Exception e) // Whatever it is, the rest of the window goes on.
        {
            failed = true;
            watch.CouldNotDraw(name, e);
            return;
        }
        if (!failed) return;
        failed = false;
        watch.Drew(name);
    }
}
