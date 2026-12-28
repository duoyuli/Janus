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
    private readonly KeyedPanel bar = new() { Padding = new(24, 12, 24, 10), BorderBrush = Theme.Line, BorderThickness = new(0, 0, 0, 1) };
    private readonly Border middle = new();
    private readonly Grid page = new() { RowDefinitions = { new() { Height = GridLength.Auto }, new(), new() { Height = GridLength.Auto } } };

    public SessionPage(RecordModel run, AppServices services)
    {
        this.run = run;
        Transcript = new(run, run.Lead, services.Effects);
        var composer = new ComposerArea(run, run.Lead, services.Effects);
        foreach (var (part, row) in new (FrameworkElement, int)[] { (bar, 0), (middle, 1), (composer, 2) })
        {
            Grid.SetRow(part, row);
            page.Children.Add(part);
        }
        Content = page;
        Watch(run, Draw, nameof(RecordModel.View), nameof(RecordModel.Loaded), nameof(RecordModel.Failure));
    }

    public Transcript Transcript { get; }

    private void Draw()
    {
        var (view, failure) = (run.View, run.Failure);
        bar.Show([new("bar", (view.Title, view.Standing), () => Parts.Row(10, 0, Parts.Heading(Parts.Text(view.Title, Face.Strong)), view.Standing is { } standing ? Parts.Text(standing.Text, Face.Note, standing.Tone.Brush()) : null))]);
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
