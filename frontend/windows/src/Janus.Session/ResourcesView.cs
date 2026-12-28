using Janus.Base;
using Janus.Design;
using Janus.State;
using Janus.Wire;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;

namespace Janus.Session;

/// <summary>What `/janus:mcp` and `/janus:skills` show over the composer: what reached this session from the resource library, in the server's words
/// (`GET {record}/resources`). To look at and to prepare a server again only. Read again when the library changes.</summary>
internal sealed partial class ResourcesView : View
{
    public const double Wide = 480;

    private readonly Border shown = new() { Padding = new(10) };
    private readonly RecordModel run;
    private readonly Conversation talk;
    private readonly JanusCommand command;
    private readonly Action close;
    /// <summary>The servers whose tools are unfolded, by name: they stay so when the panel is read again.</summary>
    private readonly HashSet<string> open = [];

    public ResourcesView(RecordModel run, Conversation talk, JanusCommand command, Action close)
    {
        (this.run, this.talk, this.command, this.close) = (run, talk, command, close);
        Content = shown;
        Watch(talk, () => shown.Child = (FrameworkElement)Parts.Loaded(talk.Resources, run.Root, Read, Section), nameof(Conversation.Resources));
        Watch(run.Root, () => _ = Read(), nameof(AppStore.LibraryChanges));
    }

    private Task Read() => run.LoadResources(talk);

    private StackPanel Section(Json all)
    {
        var part = all[command == JanusCommand.Mcp ? "mcp" : "skills"];
        var column = Parts.Column(10, Parts.Column(2, Parts.Heading(Parts.Text(part["title"].Str, Face.Strong)), Quiet(part["caption"].Str)), Said(part["empty"], Theme.Dim));
        foreach (var row in part["rows"].Array) column.Children.Add(command == JanusCommand.Mcp ? Server(row) : Skill(row));
        if (Said(part["footer"], Theme.Faint) is { } foot) column.Children.Add(foot);
        column.Children.Add(PickList.Divider());
        column.Children.Add(Parts.Link(all["manage"].Str, () =>
        {
            close();
            run.Root.OpenLibrary(command == JanusCommand.Mcp ? LibraryKind.Mcp : LibraryKind.Skill);
        }));
        return column;
    }

    private StackPanel Server(Json row)
    {
        var name = row["name"].Str;
        return Parts.Column(3, Parts.Line(8, Parts.Text(name, Face.MonoText), Parts.WarmBadge(row["status"]["badge"])), Said(row["note"], Theme.You),
            row["status"].IsNull ? null : Parts.WarmLine(row["status"], () => _ = run.Root.WarmMcp(row["item"].Str, Read)), Quiet(row["calls"].Str), Said(row["lastError"], Theme.You),
            Parts.ServerTools(row, open.Contains(name), now => _ = now ? open.Add(name) : open.Remove(name)));
    }

    private StackPanel Skill(Json row)
    {
        var about = Said(row["description"], Theme.Faint);
        if (about is not null) (about.MaxLines, about.TextTrimming) = (2, TextTrimming.CharacterEllipsis);
        return Parts.Column(3, Parts.Row(8, 0, Parts.Text(row["name"].Str, Face.MonoText), row["item"].Truthy ? Reader(row) : null), about, Quiet($"{row["origin"].Str} · {row["used"].Str}"), Said(row["skipped"], Theme.You));
    }

    /// <summary>「查看」: the skill opens over the window, so the panel closes first.</summary>
    private Button Reader(Json row)
    {
        var link = Parts.Link(L.Text("查看"), () =>
        {
            close();
            _ = run.Root.ReadSkill(row["item"].Str);
        });
        ToolTipService.SetToolTip(link, L.Text("只读查看 SKILL.md"));
        return link;
    }

    private static TextBlock Quiet(string words) => Parts.Text(words, Face.Note, Theme.Faint, wrap: true);

    private static TextBlock? Said(Json words, Microsoft.UI.Xaml.Media.Brush color) => words.Str.Length == 0 ? null : Parts.Copied(words.Str, color);
}
