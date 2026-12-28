using Janus.Base;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;

namespace Janus.Design;

/// <summary>A part of the window that follows what it shows (`Watch`) while it is on screen.</summary>
public abstract class View : UserControl
{
    private readonly List<Watching> watched = [];

    protected View()
    {
        IsTabStop = false;
        Loaded += (_, _) => { foreach (var w in watched) w.Begin(); };
        // Moved in the tree it can be told it left after it is back.
        Unloaded += (_, _) => { if (!IsLoaded) foreach (var w in watched) w.End(); };
    }

    /// <summary>Do <paramref name="draw"/> now, whenever this comes on screen, and once after <paramref name="source"/> changed, however much of it did. Naming
    /// <paramref name="properties"/> leaves the others' changes out.</summary>
    protected void Watch(Observable source, Action draw, params string[] properties)
    {
        var w = new Watching(this, source, draw, properties);
        watched.Add(w);
        draw();
        if (IsLoaded) w.Begin();
    }

    private sealed class Watching(View view, Observable source, Action draw, string[] properties)
    {
        private readonly Drawing drawing = new(view);
        private bool on, due;

        public void Begin()
        {
            if (on) return;
            on = true;
            source.Changed += Heard;
            drawing.Do(draw);
        }

        public void End()
        {
            on = false;
            source.Changed -= Heard;
        }

        private void Heard(string property)
        {
            if (due || properties.Length > 0 && !properties.Contains(property)) return;
            due = true;
            view.DispatcherQueue.TryEnqueue(() =>
            {
                due = false;
                if (on) drawing.Do(draw);
            });
        }
    }
}
