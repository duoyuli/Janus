namespace Janus.Base;

/// <summary>Where the person left a window and how large, in the screen's own pixels, how many of those made one of a page's (<paramref name="Scale"/>), and whether it filled its screen: what it goes back to from that.</summary>
public sealed record WindowPlace(int X, int Y, int Width, int Height, double Scale = 1, bool Filled = false)
{
    /// <summary>What was kept as <paramref name="key"/>; null when nothing was, or nothing a window can be.</summary>
    public static WindowPlace? Read(Defaults defaults, string key)
    {
        var kept = defaults[key];
        return (kept["x"].Double, kept["y"].Double, kept["width"].Double, kept["height"].Double, kept["scale"].Double) is ({ } x, { } y, > 0 and var width, > 0 and var height, > 0 and var scale)
            ? new((int)x, (int)y, (int)width, (int)height, scale, kept["filled"].Truthy) : null;
    }

    public void Keep(Defaults defaults, string key) => defaults.Set(key, Json.Of(("x", X), ("y", Y), ("width", Width), ("height", Height), ("scale", Scale), ("filled", Filled)));

    /// <summary>As large to the eye on a screen of another <paramref name="scale"/>.</summary>
    public WindowPlace At(double scale) => this with { Width = (int)Math.Round(Width * scale / Scale), Height = (int)Math.Round(Height * scale / Scale), Scale = scale };

    /// <summary>The same place inside <paramref name="screen"/>, what is free of the nearest screen there is now: the one it was on may be gone, or smaller.</summary>
    public WindowPlace Within(WindowPlace screen)
    {
        var (width, height) = (Math.Min(Width, screen.Width), Math.Min(Height, screen.Height));
        return this with
        {
            X = Math.Clamp(X, screen.X, screen.X + screen.Width - width), Y = Math.Clamp(Y, screen.Y, screen.Y + screen.Height - height),
            Width = width, Height = height,
        };
    }

    /// <summary>Beside a window that is there already, so that both are seen.</summary>
    public WindowPlace Beside(int by) => this with { X = X + by, Y = Y + by };
}
