using Janus.Base;
using Janus.Design;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;

namespace Janus.Review;

/// <summary>When something was recorded, which opens the audit log at that event.</summary>
public static class EventTime
{
    /// <param name="shown">The time, in words.</param>
    /// <param name="audit">Opens the log at an event; without one the time is only read.</param>
    public static FrameworkElement Of(string shown, int seq, Action<int>? audit)
    {
        var time = Parts.Text(shown, Face.Fine, Theme.Faint);
        if (audit is null) return time;
        var button = Parts.Bare(time, L.Text($"事件 {seq}，在审计日志中查看"), () => audit(seq));
        button.Padding = new(4, 0, 4, 0);
        ToolTipService.SetToolTip(button, L.Text("在审计日志中查看这条事件"));
        return button;
    }
}
