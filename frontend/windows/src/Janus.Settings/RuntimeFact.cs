using Janus.Base;
using Janus.Design;
using Janus.State;
using Janus.Wire;
using Microsoft.UI.Xaml.Controls;

namespace Janus.Settings;

/// <summary>The runtime an Agent's row names: the version Janus starts this kind of Agent with. Janus keeps it up to date in the background; only one that did not finish asks for a look.</summary>
// @project-doc docs/architecture/20261031-runtimes.md#update_check
internal sealed partial class RuntimeFact : UserControl
{
    private readonly AppStore root;
    private readonly AgentsStore agents;
    private readonly Json runtime;

    public RuntimeFact(AppStore root, AgentsStore agents, Json runtime)
    {
        (this.root, this.agents, this.runtime) = (root, agents, runtime);
        IsTabStop = false;
        var line = runtime["line"];
        var all = new Flow();
        void Say(string? words, Face? face = null, bool wrong = false)
        {
            if (!string.IsNullOrEmpty(words)) all.Children.Add(Parts.Text(words, face, wrong ? Theme.You : face is null ? Theme.Dim : null));
        }
        Say(runtime["current"].String, Face.MonoText);
        Say(runtime.Word(agents.SeenUpdates));
        if (runtime["pinned"].Truthy) Say(L.Text("不会自动更新"));
        if (line["failure"].String is { } failure)
        {
            Say(failure, wrong: true);
            var name = line["retry"].IsNull ? L.Text("装不了，查看原因") : InstallFailed ? L.Text("安装没成功，查看原因") : L.Text("更新没成功，查看原因");
            all.Children.Add(Popover.Under(Parts.Named(Parts.Link(L.Text("查看原因"), () => { }), name), 420, Reason));
        }
        else if (line["install"].Truthy) all.Children.Add(Parts.Link(L.Text("安装"), () => _ = agents.Run(Id, RuntimeAction.Install)));
        ToolTipService.SetToolTip(all, line["hover"].String);
        Content = all;
    }

    private string Id => runtime["id"].Str;
    /// <summary>A failed install, rather than a failed update: its words and its button say install.</summary>
    private bool InstallFailed => runtime["line"]["state"].Str == "installFailed";

    /// <summary>Why it did not finish: the server's words, Janus's own last steps, a retry and the whole log. The install tool's own output is in the log alone.</summary>
    private StackPanel Reason(Action close)
    {
        var line = runtime["line"];
        var recent = line["notes"].Strings;
        // None where it would only fail again.
        var again = line["retry"].IsNull ? null : Parts.Primary(InstallFailed ? L.Text("安装") : L.Text("重试更新"), () =>
        {
            close();
            _ = agents.Run(Id, line["retry"].Named(RuntimeAction.Install));
        });
        again?.IsEnabled = !line["running"].Truthy;
        var all = Parts.Column(10,
            Problem.Of(line["problem"]) is { } problem ? new ProblemView(problem, root) : Parts.Text(line["detail"].Str, Face.Note, wrap: true),
            recent.Count == 0 ? null : Parts.Fold(() => Parts.Text(L.Text("最近日志"), Face.Note), L.Text("最近日志"), false, _ => { }, () => Parts.Inset(Parts.Text(string.Join('\n', recent), Face.MonoText, Theme.Dim, wrap: true))),
            again is null ? null : Parts.Line(8, again, Parts.Link(L.Text("查看日志"), () =>
            {
                close();
                root.Show(new LogSheet(Id, L.Text("运行组件日志")));
            })));
        all.Padding = new(8);
        return all;
    }
}
