using Janus.Design;
using Janus.Wire;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Controls;

namespace Janus.Session;

/// <summary>How full a session's context is, in the composer's row: a ring and the numbers, or the last turn's tokens when the agent gives no size.</summary>
public static class ContextMeter
{
    public static FrameworkElement Make(ContextUse use)
    {
        var ring = use.Percent is { } percent
            ? new ProgressRing { IsIndeterminate = false, Value = percent, Width = 13, Height = 13, MinWidth = 0, MinHeight = 0, Foreground = use.Tone.Brush(), Background = Theme.Line2, VerticalAlignment = VerticalAlignment.Center } : null;
        if (ring is not null) AutomationProperties.SetAccessibilityView(ring, Microsoft.UI.Xaml.Automation.Peers.AccessibilityView.Raw);
        var words = Parts.Named(Parts.Text(use.Meter, Face.Fine, Theme.Faint), use.Labels);
        var meter = Parts.Line(5, ring, words);
        (meter.Background, meter.Padding) = (Theme.Clear, new(4, 0, 4, 0));
        ToolTipService.SetToolTip(meter, use.Help);
        return meter;
    }
}
