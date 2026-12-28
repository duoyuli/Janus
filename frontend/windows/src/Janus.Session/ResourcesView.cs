using Janus.Base;
using Janus.Design;
using Janus.State;
using Janus.Wire;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;

namespace Janus.Session;

/// <summary>What `/janus:mcp` and `/janus:skills` show over the composer: what reached this session from the resource library, in the server's words
/// (`GET {record}/resources`).</summary>
internal sealed partial class ResourcesView : View
{
    public const double Wide = 480;

    private readonly Border shown = new() { Padding = new(10) };

    public ResourcesView(RecordModel run, Conversation talk, JanusCommand command, Action close)
    {
        Content = shown;
        Watch(talk, () => shown.Child = (FrameworkElement)Parts.Loaded(talk.Resources, run.Root, () => run.LoadResources(talk), all => Section(all, command, run, close)), nameof(Conversation.Resources));
        _ = run.LoadResources(talk);
    }

    private static StackPanel Section(Json all, JanusCommand command, RecordModel run, Action close)
    {
        var part = all[command == JanusCommand.Mcp ? "mcp" : "skills"];
        var column = Parts.Column(10, Parts.Column(2, Parts.Heading(Parts.Text(part["title"].Str, Face.Strong)), Quiet(part["caption"].Str)), Said(part["empty"], Theme.Dim));
        foreach (var row in part["rows"].Array) column.Children.Add(command == JanusCommand.Mcp ? Server(row) : Skill(row));
        if (Said(part["footer"], Theme.Faint) is { } foot) column.Children.Add(foot);
        column.Children.Add(PickList.Divider());
        column.Children.Add(Parts.Link(all["manage"].Str, () =>
        {
            close();
            run.Root.OpenSettings(SettingsTab.Library);
        }));
        return column;
    }

    private static StackPanel Server(Json row)
    {
        var (status, tools) = (row["status"], row["tools"].Array);
        return Parts.Column(3, Parts.Text(row["name"].Str, Face.MonoText), Said(row["note"], Theme.You), Said(status["text"], status["tone"].Named(Tone.Gray) == Tone.Gray ? Theme.Dim : Theme.You), Quiet(row["calls"].Str),
            Said(row["lastError"], Theme.You),
            tools.Count == 0 ? null : Parts.Fold(() => Parts.Text(row["toolsTitle"].Str, Face.Note, Theme.Dim), row["toolsTitle"].Str, open: false, _ => { }, () =>
            {
                var list = Parts.Column(3);
                foreach (var tool in tools) list.Children.Add(Parts.Row(8, 1, Parts.Text(tool["name"].Str, Face.MonoText), Parts.Text(tool["description"].Str, Face.Note, Theme.Faint)));
                return list;
            }));
    }

    private static StackPanel Skill(Json row) =>
        Parts.Column(3, Parts.Text(row["name"].Str, Face.MonoText), Said(row["description"], Theme.Faint), Quiet($"{row["origin"].Str} · {row["used"].Str}"), Said(row["skipped"], Theme.You));

    private static TextBlock Quiet(string words) => Parts.Text(words, Face.Note, Theme.Faint, wrap: true);

    private static TextBlock? Said(Json words, Microsoft.UI.Xaml.Media.Brush color) => words.Str.Length == 0 ? null : Parts.Text(words.Str, Face.Note, color, wrap: true);
}
