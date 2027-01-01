using System.Globalization;
using Janus.Base;
using Microsoft.UI.System;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Media;
using Windows.UI;
using Windows.UI.Text;
using Windows.UI.ViewManagement;

namespace Janus.Design;

/// <summary>
/// The look of Janus, light and dark: the Mac app's colors (`JanusDesign/Theme.swift`), in Windows' own fonts. A page names a color
/// here and never writes one. Each is one brush for the whole app, whose color changes with the theme, so what is drawn
/// follows without being made again (`Follow`). In a contrast theme all are the person's own system colors.
/// </summary>
// @project-doc docs/architecture/20261227-windows_app.md#windows_ui
public static class Theme
{
    /// <summary>`Marked` is the ground of what is picked and `Touched` of what the pointer is on: in a contrast theme, which has no color for them, a part of its highlight.</summary>
    private enum Role { Ground, Marked, Touched, Text, Line, Accent, OnAccent, Veil }

    private sealed record Paint(SolidColorBrush Brush, Color Light, Color Dark, Role Role);

    private static readonly List<Paint> Paints = [];

    /// <summary>The window behind the panes: the sidebar, the title bar.</summary>
    public static readonly SolidColorBrush Ground = Of("#f3f1ea", "#18191b", Role.Ground);
    /// <summary>A page's own surface, on the ground.</summary>
    public static readonly SolidColorBrush Pane = Of("#fbfaf7", "#212225", Role.Ground);
    /// <summary>What stands on a pane: a composer, a card, a field.</summary>
    public static readonly SolidColorBrush Up = Of("#ffffff", "#2a2b2f", Role.Ground);
    /// <summary>What stands on `Up`: a tag, code.</summary>
    public static readonly SolidColorBrush Up2 = Of("#ece9e0", "#35363b", Role.Marked);
    /// <summary>The line round a card that its ground alone sets apart: in a contrast theme, where all grounds are one, it is what is left to see of it.</summary>
    public static readonly SolidColorBrush Edge = Of("#00000000", "#00000000", Role.Line);
    /// <summary>A hairline.</summary>
    public static readonly SolidColorBrush Line = Of("#35332e1a", "#ffffff14", Role.Line);
    /// <summary>A line that has to be seen: round a composer, a field.</summary>
    public static readonly SolidColorBrush Line2 = Of("#35332e2e", "#ffffff26", Role.Line);
    /// <summary>The line round the composer being typed in.</summary>
    public static readonly SolidColorBrush LineOn = Of("#35332e66", "#ffffff40", Role.Accent);
    public static readonly SolidColorBrush Ink = Of("#35332e", "#eeeef0", Role.Text);
    /// <summary>Text beside the main text.</summary>
    public static readonly SolidColorBrush Dim = Of("#625f57", "#a9aab1", Role.Text);
    /// <summary>Text that is there when looked for: times, hints.</summary>
    public static readonly SolidColorBrush Faint = Of("#706c63", "#8b8c94", Role.Text);
    /// <summary>The ground of the main action.</summary>
    public static readonly SolidColorBrush Accent = Of("#356eb6", "#eeeef0", Role.Accent);
    public static readonly SolidColorBrush AccentOver = Of("#2f62a3", "#dcdce0", Role.Accent);
    public static readonly SolidColorBrush OnAccent = Of("#ffffff", "#18191b", Role.OnAccent);
    /// <summary>The row of the page one is on.</summary>
    public static readonly SolidColorBrush Picked = Of("#e5e1d6", "#eeeef01c", Role.Marked);
    /// <summary>A row picked together with others, its box ticked.</summary>
    public static readonly SolidColorBrush Chosen = Of("#356eb624", "#eeeef024", Role.Marked);
    /// <summary>What is under the pointer, and what is pressed.</summary>
    public static readonly SolidColorBrush Over = Of("#35332e0d", "#eeeef00f", Role.Touched);
    public static readonly SolidColorBrush Pressed = Of("#35332e14", "#eeeef017", Role.Marked);
    /// <summary>What the person said.</summary>
    public static readonly SolidColorBrush Said = Of("#eeebe2", "#35363b", Role.Ground);
    /// <summary>What waits on the person, or went wrong and needs them.</summary>
    public static readonly SolidColorBrush You = Of("#b5472c", "#ff7a5c", Role.Text);
    public static readonly SolidColorBrush Add = Of("#38794f", "#4fc98a", Role.Text);
    public static readonly SolidColorBrush Del = Of("#b0414b", "#ff7f8c", Role.Text);
    /// <summary>Pieces of code (<see cref="CodeColors"/>).</summary>
    public static readonly SolidColorBrush CodeKeyword = Of("#8a4fa3", "#c9a0e6", Role.Text);
    public static readonly SolidColorBrush CodeString = Of("#356b4b", "#8fd0a5", Role.Text);
    public static readonly SolidColorBrush CodeConstant = Of("#8f4f1d", "#e5ae7c", Role.Text);
    public static readonly SolidColorBrush CodeName = Of("#2f62a3", "#8fb8ec", Role.Text);
    public static readonly SolidColorBrush CodeComment = Of("#625f57", "#a9aab1", Role.Text);
    /// <summary>The ground of a note on what went wrong, where it stands in a page.</summary>
    public static readonly SolidColorBrush Alarm = Of("#b5472c14", "#ff7a5c1c", Role.Ground);
    /// <summary>What a sheet covers.</summary>
    public static readonly SolidColorBrush Veil = Of("#35332e4d", "#0000008c", Role.Veil);
    /// <summary>The ground of what waits on the person.</summary>
    public static readonly SolidColorBrush YouGround = Of("#c8502a14", "#ff7a5c1f", Role.Ground);
    /// <summary>The ground of a line added, and of one removed.</summary>
    public static readonly SolidColorBrush AddGround = Of("#38794f1f", "#4fc98a1f", Role.Ground);
    public static readonly SolidColorBrush DelGround = Of("#b0414b1f", "#ff7f8c1f", Role.Ground);
    public static readonly SolidColorBrush Clear = new(Microsoft.UI.Colors.Transparent);

    private static readonly Dictionary<Hue, SolidColorBrush> Hues = new()
    {
        [Hue.Grey] = Of("#77736a", "#b9bac1", Role.Text),
        [Hue.Blue] = Of("#4e78cc", "#6fa8ff", Role.Text),
        [Hue.Green] = Of("#3e9470", "#55cf92", Role.Text),
        [Hue.Orange] = Of("#d18243", "#f29b52", Role.Text),
        [Hue.Violet] = Of("#8967c7", "#b795ff", Role.Text),
        [Hue.Cyan] = Of("#3c919e", "#4cc9da", Role.Text),
        [Hue.Pink] = Of("#c76792", "#f388b5", Role.Text),
        [Hue.Yellow] = Of("#9e9133", "#d0c455", Role.Text),
    };

    /// <summary>How a person's color looks.</summary>
    public static SolidColorBrush Brush(this Hue hue) => Hues[hue];

    public static SolidColorBrush Brush(this Tone tone) => tone switch
    {
        Tone.Red or Tone.Amber => You,
        Tone.Green => Add,
        Tone.Blue => Accent,
        _ => Faint,
    };

    private static SolidColorBrush Of(string light, string dark, Role role)
    {
        var paint = new Paint(new(Read(light)), Read(light), Read(dark), role);
        Paints.Add(paint);
        return paint.Brush;
    }

    private static Color Read(string hex)
    {
        var v = uint.Parse(hex.AsSpan(1), NumberStyles.HexNumber, CultureInfo.InvariantCulture);
        if (hex.Length == 7) v = (v << 8) | 0xff;
        return Color.FromArgb((byte)v, (byte)(v >> 24), (byte)(v >> 16), (byte)(v >> 8));
    }

    /// <summary>What is written in a field with these <paramref name="resources"/> is in the app's ink. A field keeps drawing its words in the color its brush had, whatever the brush turns to, so each
    /// theme has brushes of its own, which Windows changes with it.</summary>
    public static void Written(ResourceDictionary resources)
    {
        foreach (var theme in new[] { "Light", "Dark", "HighContrast" })
        {
            var its = new ResourceDictionary();
            foreach (var state in new[] { "", "PointerOver", "Focused", "Disabled" })
            {
                var p = Paints.Find(p => p.Brush == (state == "Disabled" ? Faint : Ink))!;
                its["TextControlForeground" + state] = theme switch { "Light" => new SolidColorBrush(p.Light), "Dark" => new SolidColorBrush(p.Dark), _ => p.Brush };
            }
            resources.ThemeDictionaries[theme] = its;
        }
    }

    /// <summary>Keep the colors in the theme <paramref name="root"/>, the window's page, is shown in.</summary>
    public static void Follow(FrameworkElement root)
    {
        root.ActualThemeChanged += (_, _) => Apply(root.ActualTheme);
        root.Loaded += (_, _) =>
        {
            Apply(root.ActualTheme);
            if (contrast is not null) return;
            // Turned on or off while the app runs, without the theme being another.
            contrast = ThemeSettings.CreateForWindowId(root.XamlRoot.ContentIslandEnvironment.AppWindowId);
            contrast.Changed += (_, _) => Apply(root.ActualTheme);
        };
        Apply(root.ActualTheme);
    }

    /// <summary>Kept, for what tells of a change goes with it.</summary>
    private static ThemeSettings? contrast;

    /// <summary>The colors are others now; told on the thread of the pages.</summary>
    public static event Action? Changed;

    private static void Apply(ElementTheme theme)
    {
        var system = new AccessibilitySettings().HighContrast ? new UISettings() : null;
        foreach (var p in Paints)
            p.Brush.Color = system is null || p.Role == Role.Veil ? theme == ElementTheme.Dark ? p.Dark : p.Light : p.Role switch
            {
                Role.Ground => system.UIElementColor(UIElementType.Window),
                Role.Marked => Between(system, 0.3),
                Role.Touched => Between(system, 0.15),
                Role.Accent => system.UIElementColor(UIElementType.Highlight),
                Role.OnAccent => system.UIElementColor(UIElementType.HighlightText),
                _ => system.UIElementColor(UIElementType.WindowText),
            };
        Changed?.Invoke();
    }

    /// <summary>The window's color with <paramref name="share"/> of the highlight: seen, and the window's text still reads on it.</summary>
    private static Color Between(UISettings system, double share)
    {
        Color from = system.UIElementColor(UIElementType.Window), to = system.UIElementColor(UIElementType.Highlight);
        byte Part(byte a, byte b) => (byte)Math.Round(a + (b - a) * share);
        return Color.FromArgb(255, Part(from.R, to.R), Part(from.G, to.G), Part(from.B, to.B));
    }
}

/// <summary>The steps of text. A page picks one and does not write a size.</summary>
public sealed record Face(double Size, FontWeight Weight, bool Mono = false)
{
    /// <summary>Windows' own text face, with its Chinese one where that has no glyph.</summary>
    public static readonly FontFamily Sans = new("Segoe UI Variable Text, Segoe UI, Microsoft YaHei UI");
    public static readonly FontFamily Code = new("Cascadia Mono, Consolas, Microsoft YaHei UI");
    public static readonly FontFamily Symbols = new("Segoe Fluent Icons, Segoe MDL2 Assets");

    // YaHei has no 600: asked for it, Windows takes the light one and smears it, thinner than the text around.
    private static readonly FontWeight Regular = new(400), Bold = new(700);

    /// <summary>How many times larger the person has Windows write (设置 › 辅助功能 › 文本大小).</summary>
    public static double Grown => new UISettings().TextScaleFactor;

    /// <summary>A page's title.</summary>
    public static readonly Face Display = new(28, Bold);
    /// <summary>A sheet's or a pane's title.</summary>
    public static readonly Face PaneTitle = new(20, Bold);
    public static readonly Face Heading = new(17, Bold);
    public static readonly Face Section = new(15, Bold);
    /// <summary>The text of the interface, and what is read.</summary>
    public static readonly Face Text = new(14, Regular);
    public static readonly Face Strong = new(14, Bold);
    /// <summary>What stands beside the text: a second line, a description.</summary>
    public static readonly Face Note = new(13, Regular);
    public static readonly Face NoteStrong = new(13, Bold);
    /// <summary>The smallest: a tag, a time at the end of a row.</summary>
    public static readonly Face Fine = new(12, Regular);
    public static readonly Face FineStrong = new(12, Bold);
    public static readonly Face MonoText = new(13, Regular, Mono: true);

    public FontFamily Family => Mono ? Code : Sans;
}

/// <summary>The corner radii, small and few.</summary>
public static class Radius
{
    /// <summary>A composer, a message.</summary>
    public static readonly CornerRadius Box = new(8);
    public static readonly CornerRadius Pane = new(8);
    /// <summary>Fields, notes, code.</summary>
    public static readonly CornerRadius Field = new(6);
    /// <summary>Buttons, rows, options.</summary>
    public static readonly CornerRadius Control = new(4);
    public static readonly CornerRadius Chip = new(3);
}

/// <summary>The measures of text that is read rather than glanced at.</summary>
public static class Reading
{
    /// <summary>The longest line, some 45 Chinese characters. Code and tables may be wider.</summary>
    public const double Measure = 640;
    public const double LineHeight = 22;
    /// <summary>Between two blocks.</summary>
    public const double Block = 10;
    /// <summary>Between the items of a list.</summary>
    public const double Item = 6;
    public const double OverHeading = 20;
    public const double UnderHeading = 6;
    /// <summary>The widest a picture is drawn in the text.</summary>
    public const double Picture = 820;
}
