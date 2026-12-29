using Janus.Base;

namespace Janus.State;

/// <summary>Whether the steward starts work in a project by itself, project by project.</summary>
public sealed partial class StewardStore
{
    /// <summary>Whether it starts what the person asks of it in <paramref name="project"/> at once; null while it does not work yet, or does not know the project.</summary>
    public bool? Direct(string project) => View is { Setup.Holds: false } view ? view.Handoffs.Rows.FirstOrDefault(r => r.Id == project)?.Direct : null;

    /// <summary>Turn that on, only once the person read what it risks, or off at once. Whether it is as asked now.</summary>
    public async Task<bool> SetDirect(string project, bool on)
    {
        if (on && !await Root.Services.Effects.Ask(new(L.Text($"让管家在「{Root.Project(project)?.Name ?? project}」里直接开工？"),
            L.Text("它可能听错、选错项目或人，也可能被邮件、网页里的话带偏，你还没看就开始做。\n\n做事的 Agent 会改这个项目的文件、运行命令，也会消耗额度。不是 Git 仓库的，直接改项目文件夹；Git 仓库里没有没提交的内容、也没有别的活在直接改时直接改，否则先改副本。团队做的交付时没有遗留问题就自动提交或合并，一个人做的等你说了才提交或合并。\n\n中途停下，已经做的不会撤回。"),
            L.Text("允许直接开工")))) return false;
        return await Save(("autoDispatch", Json.Of((project, on))));
    }
}
