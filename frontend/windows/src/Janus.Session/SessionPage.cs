using Janus.Base;
using Janus.Design;
using Janus.State;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;

namespace Janus.Session;

/// <summary>The page of a task or a chat, the same for both: what it is called and how it stands, the conversation, and where to write in it.</summary>
public sealed partial class SessionPage : View
{
    private readonly RecordModel run;
    private readonly Border middle = new();
    private readonly Grid page = new() { RowDefinitions = { new() { Height = GridLength.Auto }, new(), new() { Height = GridLength.Auto } } };

    public SessionPage(RecordModel run, AppServices services)
    {
        this.run = run;
        Transcript = new(run, run.Lead, services.Effects);
        var composer = new ComposerArea(run, run.Lead, services);
        foreach (var (part, row) in new (FrameworkElement, int)[] { (new SessionBar(run), 0), (middle, 1), (composer, 2) })
        {
            Grid.SetRow(part, row);
            page.Children.Add(part);
        }
        Content = page;
        SizeChanged += (_, e) => composer.Room = e.NewSize.Height;
        Watch(run, Draw, nameof(RecordModel.Loaded), nameof(RecordModel.Failure));
    }

    public Transcript Transcript { get; }

    private void Draw()
    {
        var failure = run.Failure;
        page.Children[2].Visibility = run.Loaded ? Visibility.Visible : Visibility.Collapsed;
        if (run.Loaded || failure is null) middle.Child = run.Loaded ? Transcript : null;
        else
        {
            var said = ProblemView.Note(failure, run.Root, run.Reread);
            (said.MaxWidth, said.VerticalAlignment, said.HorizontalAlignment) = (480, VerticalAlignment.Center, HorizontalAlignment.Center);
            middle.Child = said;
        }
    }
}
