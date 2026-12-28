using Janus.Base;
using Microsoft.UI.Xaml.Controls;

namespace Janus.Design;

public static partial class Parts
{
    /// <summary>A question mark beside a page's title that opens how the thing works, a line each: what the page itself need not say.</summary>
    public static Button HowItWorks(string title, params IReadOnlyList<string> lines)
    {
        var name = L.Text($"{title}怎么工作");
        var button = Symbol(Icon.Help, name, () => { });
        return Popover.Under(button, 360, _ =>
        {
            var said = Column(8, Heading(Text(name, Face.Strong)));
            foreach (var line in lines) said.Children.Add(Row(6, 1, Dot(), Text(line, Face.Note, wrap: true)));
            // Something in it takes the focus, so a screen reader reads it.
            return new ContentControl { Content = said, Padding = new(10), IsTabStop = true, HorizontalContentAlignment = Microsoft.UI.Xaml.HorizontalAlignment.Stretch };
        });
    }

    private static TextBlock Dot()
    {
        var dot = Text("·", Face.Note, Theme.Dim);
        dot.VerticalAlignment = Microsoft.UI.Xaml.VerticalAlignment.Top;
        return dot;
    }
}
