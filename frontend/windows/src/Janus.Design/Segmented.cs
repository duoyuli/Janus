using Janus.Base;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Automation.Peers;
using Microsoft.UI.Xaml.Automation.Provider;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Input;
using Microsoft.UI.Xaml.Shapes;

namespace Janus.Design;

/// <summary>One of a few, side by side: the ways a thing can be. The chosen one stands on its own ground; the arrow keys go between them.</summary>
public sealed partial class Segmented<T> : UserControl where T : notnull
{
    private readonly List<(T Value, Segment Part)> parts = [];

    /// <param name="side">The room at each side of a part's words.</param>
    public Segmented(string label, IEnumerable<(T Value, string Title)> choices, T chosen, Action<T> pick, double side = 12)
    {
        IsTabStop = false;
        var row = Parts.Line(0);
        (row.Padding, row.Background, row.CornerRadius, row.XYFocusKeyboardNavigation) = (new(2), Theme.Up, Radius.Field, XYFocusKeyboardNavigationMode.Enabled);
        foreach (var (value, title) in choices)
        {
            var part = new Segment(title, side);
            part.Click += (_, _) =>
            {
                if (part.On) return;
                Show(value);
                pick(value);
            };
            parts.Add((value, part));
            row.Children.Add(part);
        }
        HorizontalAlignment = HorizontalAlignment.Left;
        Content = Parts.Named(row, label);
        Show(chosen);
    }

    /// <summary>A dot before the words of <paramref name="value"/>, and what it means for who does not see it; none where <paramref name="mark"/> is null.</summary>
    public void Mark(T value, (Tone Tone, string Label)? mark) => parts.Find(p => EqualityComparer<T>.Default.Equals(p.Value, value)).Part?.Mark(mark);

    public void Show(T chosen)
    {
        foreach (var (value, part) in parts) part.On = EqualityComparer<T>.Default.Equals(value, chosen);
    }

    /// <summary>Where they scroll, the chosen one comes in sight.</summary>
    public void Reveal() => parts.FirstOrDefault(p => p.Part.On).Part?.StartBringIntoView(new() { AnimationDesired = false });
}

/// <summary>A part of a <see cref="Segmented{T}"/>: a button that assistive technology knows as one of several.</summary>
internal sealed partial class Segment : Button
{
    private readonly TextBlock words;
    private readonly Ellipse dot = new() { Width = 7, Height = 7, VerticalAlignment = VerticalAlignment.Center, Visibility = Visibility.Collapsed };

    public Segment(string title, double side)
    {
        words = Parts.Text(title, color: Theme.Dim);
        (Content, Padding, MinHeight, MinWidth, CornerRadius) = (Parts.Line(7, dot, words), new(side, 0, side, 0), 28, 0, Radius.Control);
        Parts.Named(this, title);
        On = false;
    }

    public void Mark((Tone Tone, string Label)? mark)
    {
        dot.Visibility = mark is null ? Visibility.Collapsed : Visibility.Visible;
        if (mark is { } how) dot.Fill = how.Tone.Brush();
        AutomationProperties.SetItemStatus(this, mark?.Label ?? "");
    }

    public bool On
    {
        get;
        set
        {
            field = value;
            Parts.Paint(this, value ? Theme.Up2 : Theme.Clear, value ? Theme.Up2 : Theme.Over, value ? Theme.Up2 : Theme.Pressed, Theme.Ink, Theme.Clear);
            words.Foreground = value ? Theme.Ink : Theme.Dim;
        }
    }

    protected override AutomationPeer OnCreateAutomationPeer() => new Peer(this);

    internal void Pick() => new ButtonAutomationPeer(this).Invoke();

    private sealed partial class Peer(Segment part) : FrameworkElementAutomationPeer(part), ISelectionItemProvider
    {
        protected override AutomationControlType GetAutomationControlTypeCore() => AutomationControlType.RadioButton;
        protected override object? GetPatternCore(PatternInterface patternInterface) => patternInterface == PatternInterface.SelectionItem ? this : null;
        public bool IsSelected => part.On;
        public IRawElementProviderSimple? SelectionContainer => null;
        public void Select() => part.Pick();
        public void AddToSelection() => part.Pick();
        public void RemoveFromSelection() => throw new InvalidOperationException("one is always chosen");
    }
}
