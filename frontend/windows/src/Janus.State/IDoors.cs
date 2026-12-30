using Janus.Wire;

namespace Janus.State;

/// <summary>Where the names in a line lead, and how work it is about is stopped, from the page the line is on.</summary>
public interface IDoors
{
    AppStore Root { get; }
    void Go(Shown.Place to);
    /// <summary>Stop <paramref name="work"/>, once the person said so.</summary>
    Task Stop(Dispatched work);
}
