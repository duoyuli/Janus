using Janus.Wire;

namespace Janus.State;

/// <summary>Starting work from a page that is not the start page (a digital employee's 「试聊」, 招聘顾问, a preset put to use): done by the start page's store, which holds what is about to start and
/// is plugged into the root where the stores are put together.</summary>
public interface IStartsWork
{
    /// <summary>Open a loose chat with <paramref name="one"/>; the person writes first.</summary>
    Task Chat(One one);
    /// <summary>The same with 招聘顾问 from the start page, where someone was missing: who it creates can then join what was being put together there.</summary>
    Task Recruit(One one);
    /// <summary>Show the start page set to <paramref name="who"/>, in <paramref name="project"/> when given.</summary>
    void Prepare(Who who, string? project);
}
