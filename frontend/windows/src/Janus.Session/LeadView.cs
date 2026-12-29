using Janus.Base;
using Janus.Design;
using Janus.State;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;

namespace Janus.Session;

/// <summary>The conversation with a record's lead under what it handed out, in the middle of its page or in another's panel; why it cannot be opened, while that is so.</summary>
public sealed partial class LeadView : View
{
    private readonly RecordModel run;
    private readonly Border shows = new();
    private readonly ConversationView talk;
    private readonly Grid page;

    /// <param name="note">Who hears what is written in it, said beside where it is written; null for what the service says of that.</param>
    public LeadView(RecordModel run, AppServices services, SideWindows windows, Func<string?>? note = null)
    {
        this.run = run;
        talk = new(run, run.Lead, services, windows, focus: true, note ?? (() => run.View.Note));
        page = new() { RowDefinitions = { new() { Height = GridLength.Auto }, new() }, Children = { new DispatchedStrip(run), talk } };
        Grid.SetRow(talk, 1);
        Content = shows;
        Watch(run, Draw, nameof(RecordModel.Loaded), nameof(RecordModel.Failure));
    }

    public Transcript Transcript => talk.Transcript;

    private void Draw()
    {
        if (run.Loaded || run.Failure is not { } failure)
        {
            Parts.Put(shows, run.Loaded ? page : null);
            return;
        }
        var said = ProblemView.Note(failure, run.Root, run.Reread);
        (said.MaxWidth, said.VerticalAlignment, said.HorizontalAlignment) = (480, VerticalAlignment.Center, HorizontalAlignment.Center);
        shows.Child = said;
    }
}
