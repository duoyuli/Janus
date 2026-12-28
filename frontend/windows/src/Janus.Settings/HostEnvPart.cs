using Janus.Base;
using Janus.Design;
using Janus.State;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Input;
using Windows.System;

namespace Janus.Settings;

/// <summary>不带给 Agent 的路径 and 试一条命令, in 权限: everything in the person's folder is linked into every agent's and MCP server's HOME, so their sign-ins and tools work there as in their terminal,
/// except the paths in one list. It only decides where tools look, not what can be read. What Janus put on the list is folded; changes apply at once, running sessions included.</summary>
internal sealed partial class HostEnvPart : View
{
    private readonly AppStore root;
    private readonly HostEnvStore store;
    private readonly StackPanel list = new();
    private readonly Border results = new();
    private readonly Dictionary<HostEnvStore.Why, bool> open = [];
    private string command = "";
    private bool trying;

    public HostEnvPart(AppStores stores)
    {
        (root, store) = (stores.Root, stores.HostEnv);
        Content = Parts.Column(0,
            Parts.Block(L.Text("不带给 Agent 的路径"), list, first: true, note: L.Text("Agent 和 MCP 服务器能用你终端里的登录和工具，包括云服务的凭据，改动的也是你的真实文件。下面这些不带给它们，免得混入你自己的 Agent 配置；想排除别的，可以自己添加。这不是安全隔离，Agent 用完整路径仍能读到。改了马上生效。")),
            Parts.FoldingBlock(L.Text("试一条命令"), store.Tried is not null, _ => { }, Tries));
        Watch(store, List, nameof(HostEnvStore.Now));
        Watch(store, Results, nameof(HostEnvStore.Tried));
        Loaded += (_, _) => _ = store.Load();
    }

    private void List()
    {
        list.Children.Clear();
        list.Children.Add(Parts.Loaded(store.Now, root, store.Load, Paths));
    }

    private StackPanel Paths(Json env)
    {
        var all = Parts.Column(0);
        foreach (var (why, paths) in store.Groups)
        {
            var title = why == HostEnvStore.Why.Agent ? L.Text("Agent 自己的配置") : L.Text("你加的");
            all.Children.Add(Parts.Lined(Parts.Fold(() => Parts.Line(8, Parts.Text(title), Parts.Text($"{paths.Count}", Face.Note, Theme.Faint)), title, open.GetValueOrDefault(why, why == HostEnvStore.Why.Custom),
                turned => open[why] = turned, () => Parts.Column(0, [.. paths.Select(Row)]))));
        }
        // Windows' own dialog picks folders or files, not both at once.
        var folders = Parts.Plain(L.Text("添加文件夹"), () => _ = Add(folders: true));
        ToolTipService.SetToolTip(folders, L.Text("在用户目录里选不带给 Agent 的文件夹，可以一次选多个；隐藏的 AppData 在选择框左边最下面"));
        var files = Parts.Plain(L.Text("添加文件"), () => _ = Add(folders: false));
        ToolTipService.SetToolTip(files, L.Text("在用户目录里选不带给 Agent 的文件，可以一次选多个；隐藏的 AppData 在选择框左边最下面"));
        var defaults = Parts.Plain(L.Text("恢复默认"), () => _ = store.Defaults());
        defaults.IsEnabled = !env["defaults"].Truthy;
        ToolTipService.SetToolTip(defaults, L.Text("回到 Janus 默认的清单：Agent 自己的配置"));
        var buttons = Parts.Line(8, folders, files, defaults);
        buttons.Margin = new(0, 14, 0, 10);
        all.Children.Add(buttons);
        all.Children.Add(Parts.Text(L.Text($"Janus 自己的数据（{string.Join(L.Text("、"), env["janusSaid"].Strings)}）也不带给 Agent，不能改。"), Face.Note, Theme.Faint, wrap: true));
        return all;
    }

    private Border Row(Json hidden)
    {
        var (path, said) = (hidden["path"].Str, hidden["said"].Str);
        var remove = Parts.Symbol(Icon.Close, L.Text($"从清单移除 {said}"), () => _ = store.Show(path), Theme.Dim, 11);
        ToolTipService.SetToolTip(remove, L.Text("移除后，这个路径会带给 Agent"));
        return Parts.Setting(said, hidden["here"].Truthy ? "" : L.Text("这台电脑上没有"), remove, mono: true);
    }

    private async Task Add(bool folders) => await store.Hide(await root.Services.Effects.PickInHome(folders));

    // MARK: Trying a command

    private StackPanel Tries()
    {
        (results.Parent as Panel)?.Children.Remove(results);
        var run = Parts.Plain(L.Text("试一下"), () => { });
        async void Try()
        {
            if (trying || string.IsNullOrWhiteSpace(command)) return;
            trying = true;
            Parts.Work(run, true, L.Text("正在试…"));
            await store.Try(command.Trim());
            trying = false;
            Parts.Work(run, false, L.Text("试一下"));
        }
        run.IsEnabled = command.Length > 0;
        run.Click += (_, _) => Try();
        var field = new TextField(L.Text("命令"), command, typed =>
        {
            command = typed;
            run.IsEnabled = !trying && !string.IsNullOrWhiteSpace(typed);
        }, L.Text("例如 gh auth status"), mono: true);
        field.KeyDown += (_, e) =>
        {
            if (e.Key != VirtualKey.Enter) return;
            e.Handled = true;
            Try();
        };
        return Parts.Column(10, Parts.Intro(L.Text("同一条命令用 PowerShell 在这台电脑和 Agent 的环境里各跑一次，看工具能不能用。最多等 20 秒。")), Parts.Row(8, 0, field, run), results);
    }

    private void Results()
    {
        if (store.Tried is not { } said) return;
        var both = new Grid { ColumnSpacing = 12 };
        foreach (var (title, r) in new[] { (L.Text("这台电脑"), said["host"]), (L.Text("Agent"), said["agent"]) })
        {
            var code = r["code"].Int;
            var output = Parts.Text(r["output"].Str.Length == 0 ? L.Text("（没有输出）") : r["output"].Str, Face.MonoText, Theme.Dim, wrap: true);
            output.IsTextSelectionEnabled = true;
            var one = Parts.Column(6, Parts.Row(8, 0, Parts.Text(title, Face.NoteStrong), Parts.Text(code is null ? L.Text("没有跑完") : code == 0 ? L.Text("成功") : L.Text($"退出码 {code.Value}"), Face.Note, code == 0 ? Theme.Dim : Theme.Del)),
                Parts.Inset(new ScrollViewer { Content = output, MaxHeight = 160 }));
            Grid.SetColumn(one, both.ColumnDefinitions.Count);
            both.ColumnDefinitions.Add(new());
            both.Children.Add(one);
        }
        results.Child = both;
    }
}
