using Janus.Base;
using Janus.Design;
using Janus.State;
using Janus.Wire;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Controls;

namespace Janus.Steward;

/// <summary>简报: all the steward writes from time to time at the left, and the one picked beside it. In a narrow panel the list is under a button over the page, which says what shows and whether another
/// waits or is new.</summary>
internal sealed partial class StewardBriefs : View
{
    /// <summary>The room the list and a page beside it need.</summary>
    private const double Least = 560;

    private readonly StewardStore store;
    private readonly Button pick;
    private readonly Border shown = new();
    private readonly BriefPaper page;
    private readonly Grid both;

    public StewardBriefs(StewardStore store, Beside beside)
    {
        this.store = store;
        page = new(store, beside);
        both = StewardParts.Beside(new BriefList(store), page);
        pick = Parts.Plain(L.Text("看哪一份"), () => Popover.Open(pick!, pick!.ActualWidth, close => new BriefList(store, close)));
        (pick.Content, pick.Margin, pick.Padding) = (shown, new(0, 0, 0, 14), new(12, 7, 12, 8));
        (pick.HorizontalAlignment, pick.HorizontalContentAlignment) = (HorizontalAlignment.Stretch, HorizontalAlignment.Stretch);
        Content = Parts.Column(0, pick, both);
        Lay(narrow: true);
        SizeChanged += (_, _) => Lay(ActualWidth < Least * Face.Grown);
        Watch(store, Draw, nameof(StewardStore.Read), nameof(StewardStore.BriefPage));
    }

    private void Lay(bool narrow)
    {
        page.Narrow = narrow;
        pick.Visibility = narrow ? Visibility.Visible : Visibility.Collapsed;
        StewardParts.Fold(both, narrow);
    }

    private void Draw()
    {
        if (store.View is not { } view) return;
        var row = store.BriefShown;
        var others = view.BriefRows.Where(r => r != row).ToList();
        var (waiting, fresh) = (others.Count(r => r.Kind == BriefKind.Proposal), others.Any(r => r.Fresh));
        var when = Parts.Text(row?.Line ?? "", Face.Note, row is { Failed: true } or { Kind: BriefKind.Proposal } ? Theme.You : Theme.Faint);
        when.MaxWidth = 170;
        var name = row?.Name ?? L.Text("再加一份");
        shown.Child = Parts.Row(8, 0, Parts.Text(name, Face.Strong), when, Parts.Waiting(waiting), fresh ? Parts.Text(L.Text("新"), Face.Fine, Theme.Accent) : null,
            Parts.Symbol(Icon.ChevronDown, 10, Theme.Faint));
        AutomationProperties.SetItemStatus(pick, string.Join(L.Text("，"), new[] { name, when.Text }.Where(s => s.Length > 0)));
        AutomationProperties.SetHelpText(pick, string.Join(L.Text("，"), others.Where(r => r.Kind == BriefKind.Proposal || r.Fresh).Select(r => $"{r.Name} {(r.Fresh ? L.Text("新") : L.Text("等你同意"))}")));
    }
}
