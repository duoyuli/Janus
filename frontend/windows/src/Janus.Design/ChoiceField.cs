using Janus.Base;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Controls;

namespace Janus.Design;

/// <summary>A choice of a <see cref="ChoiceField"/>: what it stands for, what it is called, a quieter line on it, and its kind where it is an Agent's, for its mark.</summary>
/// <param name="Widens">It lets the Agent do more than the others: marked, so it is not chosen by mistake.</param>
public sealed record Option(string Id, string Title, string Detail = "", string? AgentKind = null, bool Widens = false, bool Place = false);

/// <summary>One of many, as a form's field: what is chosen, and the list it is chosen from under it.</summary>
public sealed partial class ChoiceField : UserControl
{
    private readonly IReadOnlyList<Option> options;
    private readonly string placeholder;
    private readonly Button button;

    public ChoiceField(string label, IReadOnlyList<Option> options, string chosen, Action<string> pick, string placeholder = "")
    {
        (this.options, this.placeholder, Chosen) = (options, placeholder, chosen);
        IsTabStop = false;
        button = Parts.Plain(label, () => { });
        (button.MinHeight, button.CornerRadius, button.HorizontalAlignment) = (34, Radius.Field, HorizontalAlignment.Left);
        button.Click += (_, _) => Popover.Open(button, 300, close => List(close, pick), 480);
        Content = button;
        Lay();
    }

    public string Chosen { get; private set; }

    public bool Takes
    {
        get => button.IsEnabled;
        set => button.IsEnabled = value;
    }

    private StackPanel List(Action close, Action<string> pick)
    {
        var list = Parts.Column(0);
        foreach (var o in options)
            list.Children.Add(PickList.Row(o.Title, o.Detail, o.Id == Chosen, true, Mark(o), () =>
            {
                close();
                if (o.Id == Chosen) return;
                Chosen = o.Id;
                Lay();
                pick(o.Id);
            }, o.Place));
        return list;
    }

    private void Lay()
    {
        var now = options.FirstOrDefault(o => o.Id == Chosen);
        var words = now?.Title ?? placeholder;
        button.Content = Parts.Row(8, 1, now is null ? null : Mark(now), Parts.Text(words, color: now is null ? Theme.Faint : null), Parts.Symbol(Icon.ChevronDown, 10, Theme.Faint));
        AutomationProperties.SetItemStatus(button, words);
    }

    private static FrameworkElement? Mark(Option o) => o.AgentKind is { } kind ? new AgentLogo(kind, 16) : o.Widens ? Parts.Symbol(Icon.Warning, 14, Theme.Del) : null;
}
