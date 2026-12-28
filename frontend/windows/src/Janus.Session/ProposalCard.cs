using Janus.Base;
using Janus.Design;
using Janus.People;
using Janus.State;
using Janus.Wire;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;

namespace Janus.Session;

/// <summary>The digital employees a chat proposed, where it proposed them: to look through and save or decline while the person has not, afterwards what became of them.</summary>
public sealed partial class ProposalCard : UserControl
{
    private readonly RecordModel run;
    private readonly Line.Proposal proposal;

    public ProposalCard(RecordModel run, Line.Proposal proposal)
    {
        (this.run, this.proposal) = (run, proposal);
        IsTabStop = false;
        var open = proposal.State == Line.Proposal.States.Open;
        Content = new Border
        {
            Child = Parts.Column(10,
                Parts.Line(8, Parts.Text(proposal.Title, Face.Strong), proposal.Status.Length == 0 ? null : Parts.Text(proposal.Status, Face.Note, Theme.Faint)),
                Parts.Column(0, [.. proposal.Employees.Select(e => Employee(e, open))]), open ? Choices() : Saved()),
            Background = open ? Theme.YouGround : Theme.Up, BorderBrush = Theme.Edge, BorderThickness = new(1), CornerRadius = Radius.Pane, Padding = new(16, 12, 16, 12),
        };
    }

    private Border Employee(Line.Proposal.Employee employee, bool open)
    {
        var name = Parts.Column(1, Parts.Line(6, Parts.Text(employee.Person.Name), employee.Lead ? Parts.Tag(L.Text("负责人")) : null, employee.Change ? Parts.Tag(L.Text("修改已有")) : null),
            employee.Duty.Length == 0 ? null : Parts.Text(employee.Duty, Face.Note, Theme.Faint));
        var row = Parts.Row(10, 1, new Avatar(run.Root, employee.Person, 24), name, open ? Parts.Symbol(Icon.ChevronRight, 10, Theme.Faint) : null);
        row.Padding = new(4, 8, 4, 8);
        FrameworkElement shown = row;
        if (open)
        {
            var label = L.Text($"点开修改 {employee.Person.Name}");
            var button = Parts.Bare(row, label, () => _ = run.Root.OpenProposal(run.Id, proposal.Number, employee.N));
            button.HorizontalAlignment = HorizontalAlignment.Stretch;
            ToolTipService.SetToolTip(button, label);
            shown = button;
        }
        else row.Opacity = 0.7;
        return new() { Child = shown, BorderBrush = Theme.Line, BorderThickness = new(0, 1, 0, 0) };
    }

    private StackPanel Choices() => Parts.Line(8,
        Parts.Primary(proposal.Employees.Any(e => e.Change) ? L.Text("查看并保存…") : L.Text("查看并创建…"), () => _ = run.Root.OpenProposal(run.Id, proposal.Number)),
        Parts.Plain(L.Text("不用了"), () => _ = run.Root.DeclineProposal(run.Id, proposal.Number)));

    /// <summary>Those made or changed, a click from where they are edited; and back to what they were wanted for.</summary>
    private StackPanel? Saved()
    {
        List<Line.Proposal.Saved> saved = [.. proposal.Created, .. proposal.Updated];
        if (saved.Count == 0) return null;
        var names = new Flow { Across = 10 };
        names.Children.Add(Parts.Text(L.Text("在设置里打开"), Face.Note, Theme.Faint));
        foreach (var one in saved) names.Children.Add(Parts.Link(one.Name, () => run.Root.EditEmployee(one.Id)));
        // They were missing from what was about to start: on with that, with them in it.
        var join = proposal.Created.Count > 0 && run.Root.StartsWork is { } starts && starts.Recruits(run.Id)
            ? Parts.Primary(L.Text("加进刚才的队伍，接着开始"), () => starts.Join([.. proposal.Created.Select(c => c.Id)])) : null;
        return Parts.Column(10, names, join);
    }
}
