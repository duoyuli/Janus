using Janus.Design;
using Janus.State;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;

namespace Janus.Session;

/// <summary>One conversation of a record and where to write in it: the one in the middle of the page, or the one in the panel beside it.</summary>
public sealed partial class ConversationView : View
{
    /// <param name="windows">Where the documents an agent wrote open.</param>
    /// <param name="focus">The person writes in it as soon as it shows.</param>
    /// <param name="note">Who hears what is written, where that is worth saying.</param>
    public ConversationView(RecordModel run, Conversation talk, AppServices services, SideWindows windows, bool focus = false, Func<string?>? note = null)
    {
        Talk = talk;
        Transcript = new(run, talk, services.Effects, windows);
        var composer = new ComposerArea(run, talk, services, focus, note);
        SizeChanged += (_, e) => composer.Room = e.NewSize.Height;
        Grid.SetRow(composer, 1);
        Content = new Grid { RowDefinitions = { new(), new() { Height = GridLength.Auto } }, Children = { Transcript, composer } };
        // Who it is with is known once the record was read, and may be renamed.
        Watch(run, () => Parts.Named(this, run.With(talk.Target).Person.Name), nameof(RecordModel.View));
    }

    public Conversation Talk { get; }

    public Transcript Transcript { get; }
}
