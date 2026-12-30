using System.Runtime.CompilerServices;
using Janus.Base;
using Janus.Wire;

namespace Janus.State;

/// <summary>「新建项目」.</summary>
public sealed record NewProjectSheet() : Sheet("new-project");

/// <summary>A project being made: a folder that is there, a repository to clone, or a new empty folder.</summary>
public sealed class NewProject : Observable
{
    public enum Source { Folder, Git, Empty }

    private readonly AppStore root;
    private int looks;

    /// <summary>How long after the last key a path is looked at.</summary>
    internal TimeSpan Pause { get; init; } = TimeSpan.FromMilliseconds(250);

    public NewProject(AppStore root)
    {
        this.root = root;
        Default();
        _ = Look();
    }

    public Source From { get; set { if (Fill(ref field, value)) _ = Look(); } }
    /// <summary>The folder it is.</summary>
    public string Path { get; set { if (Fill(ref field, value)) _ = Look(); } } = "";
    /// <summary>The folder a clone or a new one goes into.</summary>
    public string Into { get; set { if (Fill(ref field, value)) _ = Look(); } } = Environment.GetFolderPath(Environment.SpecialFolder.UserProfile);
    public string Url { get; set => Fill(ref field, value); } = "";
    public string Name { get; set => Fill(ref field, value); } = "";
    /// <summary>The Agent its work goes to by default.</summary>
    public One? Who { get; set => Fill(ref field, value); }
    /// <summary>The server's default goes to it, once there is one; whoever is there already stays.</summary>
    public void Default() => Who ??= root.Setup?.DefaultWho;

    /// <summary>What is at the folder named; null while that is not known.</summary>
    public FolderFacts? Found { get; private set => Set(ref field, value); }

    /// <summary>What is still to fill in; null when it can be made.</summary>
    public string? Missing => From switch
    {
        Source.Folder when string.IsNullOrWhiteSpace(Path) => L.Text("先选一个文件夹"),
        Source.Git when string.IsNullOrWhiteSpace(Url) => L.Text("先填仓库地址"),
        Source.Empty when string.IsNullOrWhiteSpace(Name) => L.Text("先起个名字"),
        _ => Found is { Exists: false } ? L.Text("这个文件夹不存在") : null,
    };

    /// <summary>What the person fills in. Why it could not be made was said of what stood there before.</summary>
    private bool Fill<T>(ref T field, T value, [CallerMemberName] string name = "")
    {
        if (!Set(ref field, value, name)) return false;
        root.ClearSheetProblems();
        return true;
    }

    /// <summary>Ask what is at the folder named, a moment after the person stops typing.</summary>
    private async Task Look()
    {
        var mine = ++looks;
        var at = From == Source.Folder ? Path : Into;
        Found = null;
        if (string.IsNullOrWhiteSpace(at)) return;
        await Task.Delay(Pause);
        if (mine != looks) return;
        try
        {
            var said = await root.Api.Get($"/api/projects/inspect?path={Api.Q(at)}");
            if (mine == looks) Found = FolderFacts.Of(said);
        }
        catch (ApiException)
        {
            // Making it says what is wrong.
        }
    }

    /// <summary>Make it, close the sheet and go on to what is done in it first. When it cannot be made the sheet stays and says why.</summary>
    public async Task Save()
    {
        if (Missing is not null) return;
        try
        {
            var body = Json.Of(("id", ""), ("name", ""), ("who", Who?.Json ?? Json.Null));
            body = From switch
            {
                Source.Git => body.With("from", Json.Of(("git", Json.Of(("url", Url), ("into", Into))))),
                Source.Empty => body.With("from", Json.Of(("new", Json.Of(("name", Name), ("into", Into))))),
                _ => body.With("path", Path),
            };
            var made = await root.Api.Post("/api/setup/projects", body);
            await Task.WhenAll(root.LoadSetup(), root.LoadSidebar());
            root.CloseSheet();
            // A clone goes on in the sidebar; the project comes once it is done.
            if (From == Source.Git) root.Show(L.Text("正在克隆，好了会出现在侧栏里"));
            else root.Open(new Screen.Start(new(made["id"].Str)));
        }
        catch (ApiException e)
        {
            root.Fail(e);
        }
    }
}
