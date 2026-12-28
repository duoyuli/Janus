namespace Janus.Base;

/// <summary>Does what a problem's buttons say, wherever it is shown (`AppStore` in the app).</summary>
public interface IProblemHost
{
    /// <summary>Whether a button to <paramref name="to"/> can be done: a retry only where there is one to do (<paramref name="retry"/>), a place only where the app has it.</summary>
    bool Can(Problem.Target to, Func<Task>? retry);
    Task Perform(Problem.Target to, Func<Task>? retry);
    /// <summary>Puts <paramref name="text"/> on the clipboard and says so.</summary>
    void Copy(string text);
    /// <summary>「反馈这个问题」.</summary>
    Task Report(Problem problem);
}

/// <summary>What is over the window's page, as the editor in it leaves.</summary>
public interface ISheetHost
{
    void CloseSheet();
    /// <summary>What went wrong in it before is past: it tries again.</summary>
    void ClearSheetProblems();
    /// <summary>Asks before what was not saved goes. Whether it may.</summary>
    Task<bool> MayDiscard();
}
