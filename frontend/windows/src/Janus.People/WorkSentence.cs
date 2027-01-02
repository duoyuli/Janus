using Janus.Base;
using Janus.Design;
using Janus.State;
using Janus.Wire;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;

namespace Janus.People;

/// <summary>The sentence that says where a piece of work is done and who does it, each name a choice where it stands.</summary>
public static class WorkSentence
{
    /// <summary>The names' places in the sentence, which differ by language.</summary>
    public static readonly string Where = "\uFFFC", Person = "\uFFFD";

    /// <param name="line">The sentence, with <see cref="Where"/> and <see cref="Person"/> for the names.</param>
    public static Flow Of(string line, Face face, Func<FrameworkElement> where, Func<FrameworkElement> person)
    {
        var flow = new Flow();
        foreach (var piece in line.Replace(Where, $"\n{Where}\n", StringComparison.Ordinal).Replace(Person, $"\n{Person}\n", StringComparison.Ordinal)
            .Split('\n', StringSplitOptions.RemoveEmptyEntries | StringSplitOptions.TrimEntries))
            flow.Children.Add(piece == Where ? where() : piece == Person ? person() : Parts.Text(piece, face));
        return flow;
    }

    /// <summary>Where it is done, and the places to pick from.</summary>
    public static DropDownButton Place(string name, Face face, IEnumerable<MenuFlyoutItemBase> places) => Token(name, L.Text($"在哪里：{name}"), face, places);

    /// <summary>Who does it, and everyone who may; one person alone unless <paramref name="teams"/>.</summary>
    /// <param name="gather">What starts a team put together for this once, asked as the list opens; null where that is not offered.</param>
    public static DropDownButton Doer(AppStore store, string name, Face face, Who? who, bool teams, Action<Who> pick, Func<Action?>? gather = null)
    {
        var token = Token(name, Doing(name), face, []);
        token.Flyout = null;
        token.Click += (_, _) => WhoPicker.Open(store, token, who, teams, to => { if (to is not null) pick(to); }, gather?.Invoke());
        return token;
    }

    /// <summary>Who does it, where 项目主控 does not see to that: an Agent, or one of the teams kept.</summary>
    /// <param name="teams">Teams are offered: not in a temporary chat, which one Agent alone has.</param>
    public static DropDownButton Named(AppStore store, string name, Face face, Who? who, bool teams, Action<Who> pick)
    {
        var token = Token(name, Doing(name), face, []);
        token.Flyout = null;
        token.Click += (_, _) => WhoPicker.OpenNamed(store, token, who, teams, pick);
        return token;
    }

    /// <summary>Who does it, where that is not the person's to pick.</summary>
    public static TextBlock Settled(string name, Face face) => Parts.Named(Parts.Text(name, face), Doing(name));

    private static string Doing(string name) => L.Text($"谁来做：{name}");

    private static DropDownButton Token(string name, string label, Face face, IEnumerable<MenuFlyoutItemBase> menu)
    {
        var token = Parts.Choice(name, label, menu, face);
        token.Background = Theme.Up2;
        return token;
    }
}
