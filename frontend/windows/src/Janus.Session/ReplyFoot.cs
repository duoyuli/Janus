using Janus.Base;
using Janus.Design;
using Janus.Wire;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;

namespace Janus.Session;

/// <summary>Under a reply that ended its turn: when it was said and 「复制」, in view while the pointer or the keyboard is there, and always there for a screen reader. Its line is kept
/// free, so the conversation does not move as it comes and goes; a little of it lies in the space before what follows.</summary>
internal static class ReplyFoot
{
    private const double Tall = 20, Within = 4;

    public static Grid Under(FrameworkElement words, Row.Told said, Action<string> copy)
    {
        var take = Parts.Bare(Parts.Line(4, Parts.Symbol(Icon.Copy, 11, Theme.Dim), Parts.Text(L.Text("复制"), Face.Fine, Theme.Dim)), L.Text("复制"), () => copy(said.Words));
        (take.Padding, take.VerticalAlignment) = (new(4, 1, 4, 1), VerticalAlignment.Center);
        ToolTipService.SetToolTip(take, L.Text("复制这条回复的原文"));
        var at = Parts.Text(said.At, Face.Fine, Theme.Faint);
        at.VerticalAlignment = VerticalAlignment.Center;
        var foot = Parts.Line(6, at, take);
        (foot.Height, foot.Opacity) = (Tall, 0);
        // A ground of its own: the pointer is on it between the words too.
        var all = new Grid { Background = Theme.Clear, Children = { Parts.Column(0, words, foot) } };
        var (over, used) = (false, false);
        void Show() => foot.Opacity = over || used ? 1 : 0;
        all.PointerEntered += (_, _) => { over = true; Show(); };
        all.PointerExited += (_, _) => { over = false; Show(); };
        take.GotFocus += (_, _) => { used = take.FocusState == FocusState.Keyboard; Show(); };
        take.LostFocus += (_, _) => { used = false; Show(); };
        // Held by what the view places: a margin of this one's own would be written over there.
        all.Children[0].SetValue(FrameworkElement.MarginProperty, new Thickness(0, 0, 0, -Within));
        return all;
    }
}
