using Janus.Design;
using Janus.State;
using Janus.Wire;

namespace Janus.People;

/// <summary>Something in the way, with the button that goes where it is put right.</summary>
public static class FixLine
{
    public static Flow Of(AppStore store, Fix fix)
    {
        var line = new Flow { Children = { Parts.Text(fix.Text, Face.Note, Theme.You, wrap: true) } };
        if (fix.Action is { Length: > 0 } action && store.WayTo(fix) is { } go) line.Children.Add(Parts.Link(action, go));
        return line;
    }
}
