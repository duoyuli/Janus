using Janus.Base;
using Janus.Design;
using Janus.People;
using Janus.State;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Media;

namespace Janus.Session;

/// <summary>An Agent ran out of quota and those on it stopped: go on on another one, or on the same once the person dealt with it. What is picked is the record's (`QuotaAnswer`).</summary>
public sealed partial class QuotaCard : View
{
    /// <summary>Under a round mark: where its words begin.</summary>
    private const double Inset = 28;

    public QuotaCard(RecordModel run, QuotaAnswer answer)
    {
        var wait = answer.Wait;
        var card = Parts.Column(10, Parts.Row(8, 1, new Avatars(run.Root, [.. wait.Members.Select(run.Who)]), Said(wait.Title, Face.Strong)), Said(wait.Line, Face.Note, Theme.Dim), Said(wait.Resets, Face.Note, Theme.Dim));

        RadioButton? swap = null;
        DropDownButton? others = null;
        TextBlock? changes = null;
        string? marked = null;
        if (answer.Other is { } first)
        {
            swap = Way(L.Text("换成"), wait.Key, () => { if (!answer.Swapping) answer.Swap(answer.Other!.Agent); });
            // The server lists other accounts of the same kind first.
            (others, changes) = (Parts.Choice(first.Name, L.Text("换成哪个 Agent"), []), Under());
            card.Children.Add(Parts.Column(2, Parts.Line(4, swap, others, Middle(Parts.Text(L.Text("接着做")))), changes));
        }
        var stay = Way(L.Text($"我处理好了，还用 {wait.Agent}"), wait.Key, () => { if (answer.Swapping) answer.Stay(); });
        var note = Under();
        note.Text = wait.Note;
        card.Children.Add(Parts.Column(2, stay, note));

        // It says who goes on: the ways above may be out of view in a low window.
        var go = Parts.Primary("", () => _ = answer.Send());
        var always = Parts.Named(new CheckBox { MinWidth = 0, IsChecked = answer.Always }, L.Text($"以后 {wait.Agent} 额度用完都这样换，不再问我"));
        always.Content = Parts.Text(L.Text($"以后 {wait.Agent} 额度用完都这样换，不再问我"), Face.Note, Theme.Dim, wrap: true);
        always.Checked += (_, _) => answer.Always = true;
        always.Unchecked += (_, _) => answer.Always = false;
        var foot = new Flow();
        foot.Children.Add(go);
        foot.Children.Add(always);
        card.Children.Add(foot);
        Content = Stops.Slab(card);
        Parts.Named(this, wait.Title);
        Watch(answer, () =>
        {
            stay.IsChecked = !answer.Swapping;
            if (swap is not null) swap.IsChecked = answer.Swapping;
            if (answer.Other is { } now && others is not null)
            {
                (((TextBlock)others.Content).Text, changes!.Text) = (now.Name, now.Line);
                if (marked != now.Agent) others.Flyout = Parts.Menu(wait.Choices.Select(c => Parts.Pick(c.Name, c.Agent == now.Agent, () => answer.Swap(c.Agent))));
                marked = now.Agent;
            }
            Parts.Named(go, answer.GoOn);
            go.Content = answer.GoOn;
            go.IsEnabled = !answer.Sending;
            always.Visibility = answer.Swapping ? Visibility.Visible : Visibility.Collapsed;
        });
    }

    /// <summary>One way to go on.</summary>
    private static RadioButton Way(string words, string group, Action pick)
    {
        var way = Parts.Named(new RadioButton { Content = Parts.Text(words), GroupName = $"quota {group}", MinWidth = 0 }, words);
        // Arrow keys and screen readers check it without a click.
        way.Checked += (_, _) => pick();
        return way;
    }

    private static TextBlock Middle(TextBlock text)
    {
        text.VerticalAlignment = VerticalAlignment.Center;
        return text;
    }

    /// <summary>What a way means, under it.</summary>
    private static TextBlock Under()
    {
        var text = Parts.Text("", Face.Note, Theme.Dim, wrap: true);
        text.Margin = new(Inset, 0, 0, 0);
        return text;
    }

    private static TextBlock? Said(string words, Face face, Brush? color = null)
    {
        if (words.Length == 0) return null;
        var said = Parts.Text(words, face, color, wrap: true);
        said.IsTextSelectionEnabled = true;
        return said;
    }
}
