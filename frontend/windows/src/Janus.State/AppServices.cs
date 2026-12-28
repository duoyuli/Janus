using Janus.Base;
using Janus.Platform;

namespace Janus.State;

/// <summary>What the stores and the pages reach the system through, built once by the composition root.</summary>
public sealed record AppServices(ISystemEffects Effects, Defaults Defaults);
