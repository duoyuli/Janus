using Janus.Platform;

namespace Janus.State;

/// <summary>「更新内容」: what the versions changed, the newer first.</summary>
public sealed record WhatsNewSheet(IReadOnlyList<VersionNotes> Versions) : Sheet("whats-new");
