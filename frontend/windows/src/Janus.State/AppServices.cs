using Janus.Base;
using Janus.Platform;

namespace Janus.State;

/// <summary>What the stores and the pages reach the system through, built once by the composition root.</summary>
/// <param name="Version">This app's release; "0" when it runs from source.</param>
public sealed record AppServices(ISystemEffects Effects, Defaults Defaults, string Version = "0");
