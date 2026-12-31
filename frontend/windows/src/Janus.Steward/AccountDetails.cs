using Janus.Base;
using Janus.Design;
using Janus.State;
using Janus.Wire;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;

namespace Janus.Steward;

/// <summary>What unfolds under a connected account: how it is used, what the person wants of it, what came in today and what was left aside, the latest it brought in, what goes to the model, its tools,
/// and its sign-in.</summary>
internal sealed class AccountDetails(StewardStore store, StewardSource source, StewardAccount account)
{
    public IEnumerable<Keyed> Rows()
    {
        if (account.Use is { } use) yield return new("use", use, () => Used(use));
        if (account.Want is { } want) yield return new("want", want, () => new WantEditor(store, source.Id, want));
        if (account.Today is var (line, left, note))
        {
            var open = store.Aside.Contains(source.Id);
            yield return new("today", (line, left.Count > 0, open), () => Parts.Column(4, Parts.Text(line, color: Theme.Dim), left.Count == 0 ? null
                : Start(StewardParts.Link(open ? L.Text("收起跳过的") : L.Text("看跳过的"), L.Text($"{(open ? L.Text("收起跳过的") : L.Text("看跳过的"))}「{source.Name}」"), () =>
                {
                    store.ShowAside(source.Id, !open);
                    return Task.CompletedTask;
                }))));
            if (open && left.Count > 0) yield return new("aside", (left, note), () => Parts.Column(8, [Parts.Text(note, Face.Note, Theme.Faint, wrap: true), .. left.Select(k =>
                Parts.Row(10, 0, Lines.Two(k.Title, k.Line), StewardParts.Link(k.Collect, L.Text($"{k.Collect}「{k.Title}」"), () => store.CollectLike(source.Id, k))))]));
        }
        if (account.Recent.Count > 0) yield return new("recent", account.Recent, () => Parts.Column(6, [Parts.Text(L.Text("最近收进"), color: Theme.Dim), .. account.Recent.Select(r =>
            Parts.Row(10, 0, Lines.Two(r.Title, r.Detail), r.Link is { } link ? Parts.Named(Parts.Link(L.Text("原文"), () => store.Root.Services.Effects.Open(link)), L.Text($"{L.Text("原文")}「{r.Title}」")) : null))]));
        yield return new("facts", (account.Collects, account.Egress, account.Tools, account.Signed), () => Parts.Facts(
            (L.Text("收什么"), Said(account.Collects)), (L.Text("发给模型"), Said(account.Egress)), (L.Text("回答时能查"), Said(string.Join(L.Text("、"), account.Tools))), (L.Text("账号"), Said(account.Signed))));
        yield return new("acts", (account.State, account.SignsOut), Acts);
    }

    private static TextBlock? Said(string words) => words.Length == 0 ? null : StewardParts.Readable(words, Face.Note);

    private static Button Start(Button button)
    {
        button.HorizontalAlignment = HorizontalAlignment.Left;
        return button;
    }

    /// <summary>A server of the person's own is only looked into, or collected from too.</summary>
    private Grid Used(StewardAccount.Uses use)
    {
        Switch on = null!;
        on = new(L.Text($"{use.Label}「{source.Name}」"), use.Collect, async to => { if (!await store.ChangeSource(source.Id, ("uses", to ? "collect" : "lookup"))) on.Show(!to); });
        return Parts.Row(12, 0, Lines.Two(use.Label, use.Line), on);
    }

    private StackPanel Acts()
    {
        Button? tools = null, sign = null;
        if (account.Preset == StewardPreset.Custom) tools = Parts.Named(Parts.Plain(L.Text("选工具…"), () => _ = StewardParts.Once(tools!, () => store.ConnectAgain(source, ConnectStep.Tools))), L.Text($"{L.Text("选工具…")}「{source.Name}」"));
        var signed = account is { SignsOut: true, State: not AccountState.Login };
        var words = signed ? L.Text("退出登录") : account.SignInAgain;
        // A server that asks for no sign-in has none to give up.
        if (signed || account.State == AccountState.Login)
            sign = Parts.Named(Parts.Plain(words, () => _ = StewardParts.Once(sign!, () => signed ? store.SignOut(source) : store.ConnectAgain(source, ConnectStep.Login))), L.Text($"{words}「{source.Name}」"));
        return Parts.Line(8, tools, sign);
    }
}

/// <summary>What the person wants of a connected account, changed in place and saved as a whole. What is written there and not saved is the store's: this is made anew when what is saved
/// changes.</summary>
internal sealed partial class WantEditor : UserControl
{
    public WantEditor(StewardStore store, string source, AccountWant want)
    {
        IsTabStop = false;
        Button save = null!;
        var acts = Parts.Line(8);
        void Offer(string text)
        {
            acts.Visibility = text == want.Text ? Visibility.Collapsed : Visibility.Visible;
            save.IsEnabled = !string.IsNullOrWhiteSpace(text);
        }
        var written = store.Want(source, want.Text);
        var field = WantField(want, written, text =>
        {
            store.WriteWant(source, want.Text, text);
            Offer(text);
        });
        save = Parts.Primary(L.Text("保存"), () => _ = StewardParts.Once(save, () => store.SaveWant(source)));
        acts.Children.Add(save);
        acts.Children.Add(Parts.Plain(L.Text("还原"), () =>
        {
            store.WriteWant(source, want.Text, want.Text);
            field.Input.Show(want.Text);
            Offer(want.Text);
        }));
        Offer(written);
        Content = Parts.Column(8, field.Whole, acts);
    }

    /// <summary>The field, as the sheet that connects an account has it too, with what the text is for.</summary>
    public static (StackPanel Whole, TextField Input) WantField(AccountWant want, string text, Action<string> typed)
    {
        var input = new TextField(L.Text("想收什么"), text, typed, want.Default, lines: 90);
        return (Parts.FormField(L.Text("想收什么"), input, want.Note), input);
    }
}
