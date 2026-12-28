using Janus.Base;
using Janus.Design;
using Janus.State;
using Janus.Wire;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;

namespace Janus.Steward;

/// <summary>Before the steward can work: what it is for, then the two things it needs, a model of the person's own and their consent to read, which says what goes where. The model is filled in
/// where it is changed later, Settings › 管家. The consent is to what these lines say: a change to what the steward reads, sends, keeps or deletes changes them too.</summary>
internal sealed partial class StewardStart : View
{
    private readonly StewardStore store;
    private readonly KeyedPanel steps = new() { Spacing = 14 };

    public StewardStart(StewardStore store)
    {
        this.store = store;
        var column = Parts.Column(0, Parts.Heading(Parts.Text(L.Text("让管家替你留意"), Face.Display, wrap: true)), Said(L.Text("它看你打开的信息源，记下要跟进的事，写每天的简报，也能替你把活派到项目里。")), steps);
        column.Padding = new(20, 60, 20, 30);
        ((FrameworkElement)column.Children[1]).Margin = new(0, 14, 0, 22);
        Content = new ScrollViewer { Content = Parts.Middle(column, 740 + 40), HorizontalScrollMode = ScrollMode.Disabled, HorizontalScrollBarVisibility = ScrollBarVisibility.Disabled };
        Watch(store, Draw, nameof(StewardStore.Read));
    }

    private void Draw()
    {
        if (store.View?.Setup is not { } setup) return;
        var ready = setup.Step == StewardStep.Consent;
        steps.Show([new("model", (ready, setup.Model), () => Model(setup, ready)), new("consent", (ready, setup.BaseUrl, setup.ActsNote), () => Consent(setup, ready))]);
    }

    private Border Model(StewardSetup setup, bool ready)
    {
        void Open() => store.Root.OpenSettings(SettingsTab.Steward);
        return Step(L.Text("先给它一个模型"),
            Said(ready ? L.Text($"{setup.Model}，已填好密钥。") : L.Text("要一个接口地址、模型名和密钥。它不用你的 Claude 或 Codex 账号。")),
            ready ? Parts.Plain(L.Text("修改"), Open) : Parts.Primary(L.Text("去填"), Open));
    }

    private Border Consent(StewardSetup setup, bool ready)
    {
        var where = setup.BaseUrl.Length == 0 ? "" : L.Text($"（{setup.BaseUrl}）");
        Button agree = null!;
        agree = Parts.Primary(L.Text("同意，开始"), () => _ = StewardParts.Once(agree, () => store.Consent(true)));
        agree.IsEnabled = ready;
        return Step(L.Text("再同意它读取"),
            Said(L.Text($"信息源里有大量私人内容。它干活时，读到的会发给你填的那个接口{where}；想更私密，就用这台电脑上的模型服务。")),
            Said(setup.ActsNote),
            Said(L.Text("收进来的内容只存在这台电脑上，不加密，随时能全部删掉。收拾你的文件夹要你先点头。")),
            Said(L.Text("同意之前，它不收集也不干活；读哪些地方，之后一个个打开。")),
            agree);
    }

    private static TextBlock Said(string text) => Parts.Text(text, color: Theme.Dim, wrap: true);

    private static Border Step(string title, params ReadOnlySpan<UIElement?> parts) =>
        new() { Child = Parts.Column(8, [Parts.Heading(Parts.Text(title, Face.Strong)), .. parts]), Background = Theme.Up, BorderBrush = Theme.Edge, BorderThickness = new(1), CornerRadius = Radius.Pane, Padding = new(18, 16, 18, 16) };
}
