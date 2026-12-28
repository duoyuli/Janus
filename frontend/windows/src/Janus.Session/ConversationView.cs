using Janus.Design;
using Janus.State;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;

namespace Janus.Session;

/// <summary>One conversation of a record and where to write in it: the one in the middle of the page, or the one in the panel beside it.</summary>
public sealed partial class ConversationView : UserControl
{
    /// <param name="windows">Where the documents an agent wrote open.</param>
    /// <param name="focus">The person writes in it as soon as it shows.</param>
    public ConversationView(RecordModel run, Conversation talk, AppServices services, SideWindows windows, bool focus = false)
    {
        (Talk, IsTabStop) = (talk, false);
        Transcript = new(run, talk, services.Effects, windows);
        var composer = new ComposerArea(run, talk, services, focus);
        SizeChanged += (_, e) => composer.Room = e.NewSize.Height;
        Grid.SetRow(composer, 1);
        Content = new Grid { RowDefinitions = { new(), new() { Height = GridLength.Auto } }, Children = { Transcript, composer } };
        Parts.Named(this, run.Who(talk.Target.What == Wire.SessionTarget.Kind.Member ? talk.Target.Id : talk.Target.Key).Name);
    }

    public Conversation Talk { get; }

    public Transcript Transcript { get; }
}
