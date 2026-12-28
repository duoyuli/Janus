using System.Collections;
using System.Runtime.CompilerServices;

namespace Janus.Base;

/// <summary>A list that is never changed and equals another with the same in it, so records that hold one compare by what they
/// say: an answer that says the same as before draws nothing again.</summary>
[CollectionBuilder(typeof(Many), nameof(Many.Of))]
public sealed class Many<T>(T[] items) : IReadOnlyList<T>, IEquatable<Many<T>>
{
    public T this[int index] => items[index];
    public int Count => items.Length;
    public IEnumerator<T> GetEnumerator() => ((IEnumerable<T>)items).GetEnumerator();
    IEnumerator IEnumerable.GetEnumerator() => items.GetEnumerator();
    public bool Equals(Many<T>? other) => other is not null && items.AsSpan().SequenceEqual(other.Items);
    public override bool Equals(object? obj) => Equals(obj as Many<T>);
    public override int GetHashCode() => items.Length == 0 ? 0 : HashCode.Combine(items.Length, items[0]);
    private ReadOnlySpan<T> Items => items;
}

public static class Many
{
    public static Many<T> Of<T>(ReadOnlySpan<T> items) => new(items.ToArray());
}
