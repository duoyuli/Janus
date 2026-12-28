namespace Janus.Platform;

/// <summary>Janus's gate for the taskbar, drawn at the size Windows asks for: an arch with a seam and two eyes, the mark of the Mac app's menu bar (`MenuBarMark`), and a dot while something waits.</summary>
public static class TrayMark
{
    /// <summary>Points looked at across each pixel, for soft edges.</summary>
    private const int Fine = 8;

    /// <summary>Its pixels from the top left, blue, green, red and how solid, each a byte.</summary>
    /// <param name="light">The taskbar is light: the mark is dark on it.</param>
    public static byte[] Draw(int side, bool light, bool dot)
    {
        var pixels = new byte[side * side * 4];
        var ink = light ? (B: 0x1a, G: 0x1a, R: 0x1a) : (B: 0xff, G: 0xff, R: 0xff);
        // The colors of what waits on the person (`Theme.You`).
        var red = light ? (B: 0x2c, G: 0x47, R: 0xb5) : (B: 0x5c, G: 0x7a, R: 0xff);
        for (var y = 0; y < side; y++)
        for (var x = 0; x < side; x++)
        {
            var (mark, spot) = (0, 0);
            for (var i = 0; i < Fine * Fine; i++)
            {
                var (u, v) = ((x + (i % Fine + 0.5) / Fine) / side, (y + (i / Fine + 0.5) / Fine) / side);
                var from = double.Hypot(u - 0.80, v - 0.80);
                if (dot && from < 0.19) spot++;
                // Some room round the dot keeps it apart from the arch.
                else if ((!dot || from > 0.25) && InGate(u, v)) mark++;
            }
            if (mark + spot == 0) continue;
            byte Mix(int a, int b) => (byte)((a * mark + b * spot) / (mark + spot));
            var at = (y * side + x) * 4;
            (pixels[at], pixels[at + 1], pixels[at + 2]) = (Mix(ink.B, red.B), Mix(ink.G, red.G), Mix(ink.R, red.R));
            pixels[at + 3] = (byte)(255 * (mark + spot) / (Fine * Fine));
        }
        return pixels;
    }

    /// <summary>Whether the arch is there, in a square of one.</summary>
    private static bool InGate(double u, double v)
    {
        const double r = 0.38, high = 0.82, bottom = 0.92, top = bottom - high, spring = top + r;
        var across = Math.Abs(u - 0.5);
        if (v > bottom || across > r || (v < spring && double.Hypot(across, v - spring) > r)) return false;
        if (across < 0.03 && v > top + high * 0.03 && v < top + high * 0.97) return false;
        return double.Hypot(across - 0.16, v - (top + high * 0.40)) > 0.075;
    }
}
