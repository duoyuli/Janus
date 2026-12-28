using Janus.Base;

namespace Janus.Wire;

/// <summary>Something the server sends, read by name here once: a view names its fields, so one the server renames is a compile error and not
/// an empty line, and a field the app does not know changes nothing but whether two are equal.</summary>
public abstract class Served(Json json) : IEquatable<Served>
{
    /// <summary>As the server sent it: what an editor starts from.</summary>
    public Json Json { get; } = json;

    public bool Equals(Served? other) => other is not null && GetType() == other.GetType() && Json == other.Json;
    public override bool Equals(object? obj) => Equals(obj as Served);
    public override int GetHashCode() => Json.GetHashCode();
}
