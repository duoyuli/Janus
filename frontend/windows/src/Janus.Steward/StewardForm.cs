using Janus.Base;
using Janus.Design;
using Janus.State;
using Janus.Wire;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;

namespace Janus.Steward;

/// <summary>The model the steward uses, saved together, and once saved, to try. The key is typed into the system's own field for one, and never shown again once saved.</summary>
internal sealed partial class StewardForm : View
{
    /// <summary>Wide enough for the longest kind of endpoint there is.</summary>
    private const double Wide = 340;

    private readonly StewardStore store;
    private readonly StewardModel model;
    private readonly KeyedPanel fields = new();
    private readonly Border tried = new();
    private readonly Button test, save;
    private TextField? url, name;
    /// <summary>Counts the saves: the field for the key is made again, empty.</summary>
    private int saves;

    public StewardForm(StewardStore store, StewardSetup setup)
    {
        (this.store, model) = (store, new(store, setup));
        test = Parts.Plain(L.Text("试连"), () => _ = store.Try());
        save = Parts.Primary(L.Text("保存"), Save);
        Content = Parts.Column(0, fields, Parts.Lined(Parts.Row(20, 0, Parts.Column(1, Parts.Text(L.Text("连接")), tried), Parts.Line(8, test, save))));
        Watch(store, () =>
        {
            if (store.View is { } view) model.Take(view.Setup);
            Draw();
        }, nameof(StewardStore.Read), nameof(StewardStore.Trying), nameof(StewardStore.Tried));
        Watch(model, Draw);
    }

    private async void Save()
    {
        await model.Save();
        if (model.Key.Length > 0) return;
        saves++;
        Draw();
    }

    private void Draw()
    {
        if (store.View?.Setup is not { } setup) return;
        var picked = model.Picked;
        fields.Show([
            new("api", (setup.Apis, model.ApiId), () => Parts.Setting(L.Text("接口类型"), "", Sized(new ChoiceField(L.Text("接口类型"), [.. setup.Apis.Select(a => new Option(a.Id, a.Label))], model.ApiId, v => model.ApiId = v, L.Text("选一个"))))),
            new("url", picked, () => Parts.Setting(L.Text("地址"), picked?.Detail ?? "", url = Sized(new TextField(L.Text("地址"), model.BaseUrl, t => model.BaseUrl = t, picked?.UrlHint ?? "", mono: true, enter: Save)))),
            new("name", picked, () => Parts.Setting(L.Text("模型名"), "", name = Sized(new TextField(L.Text("模型名"), model.Model, t => model.Model = t, picked?.ModelHint ?? "", mono: true, enter: Save)))),
            new("key", (setup.KeySet, saves), () => Parts.Setting(L.Text("密钥"), L.Text("存在这台电脑上，保存后不再显示。"),
                Sized(new SecretField(L.Text("密钥"), model.Key, t => model.Key = t, setup.KeySet ? L.Text("已保存，留空不改") : L.Text("API 密钥"))))),
        ]);
        url?.Show(model.BaseUrl);
        name?.Show(model.Model);
        test.Visibility = model.Tries ? Visibility.Visible : Visibility.Collapsed;
        test.IsEnabled = !model.Dirty && store.Trying is null;
        save.IsEnabled = model.CanSave;
        tried.Child = store.Trying is { } since ? Parts.Ticking(() => L.Text($"正在试连… {((int)(DateTime.UtcNow - since).TotalSeconds).ToString(L.Culture)} 秒"), Face.Note, Theme.Faint)
            : store.Tried is { } went ? StewardParts.Readable(went.Text, Face.Note, went.Ok ? Theme.Add : Theme.Del)
            : Parts.Text(model.Dirty ? L.Text("改过，还没保存。") : L.Text("让模型回一句话，看设置对不对、有多快。"), Face.Note, Theme.Faint, wrap: true);
    }

    private static T Sized<T>(T field) where T : FrameworkElement
    {
        field.Width = Wide;
        return field;
    }
}
