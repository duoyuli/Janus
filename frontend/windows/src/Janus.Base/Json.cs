using System.Buffers;
using System.Globalization;
using System.Text;
using System.Text.Encodings.Web;
using System.Text.Json;

namespace Janus.Base;

/// <summary>
/// A JSON value. Event data and some API replies are open-ended, so the app keeps them as values and reads
/// fields by name: a field the app does not know changes nothing, one that is missing reads as null.
/// Two are equal when they hold the same.
/// </summary>
public sealed class Json : IEquatable<Json>
{
    public static readonly Json Null = new(null);
    private static readonly Json True = new(true), False = new(false);
    private static readonly JsonWriterOptions Compact = new() { Encoder = JavaScriptEncoder.UnsafeRelaxedJsonEscaping };
    private static readonly JsonWriterOptions Indented = new() { Encoder = JavaScriptEncoder.UnsafeRelaxedJsonEscaping, Indented = true };

    // null, bool, double, string, Json[] or Dictionary<string, Json>; never changed once made.
    private readonly object? value;

    private Json(object? value) => this.value = value;

    // MARK: Parsing and writing

    /// <summary>The value written in <paramref name="utf8"/>; nothing at all reads as an empty object.</summary>
    public static Json Parse(ReadOnlyMemory<byte> utf8)
    {
        if (utf8.IsEmpty) return Of([]);
        using var document = JsonDocument.Parse(utf8);
        return From(document.RootElement);
    }

    public static Json Parse(string text) => Parse(Encoding.UTF8.GetBytes(text));

    private static Json From(JsonElement e) => e.ValueKind switch
    {
        JsonValueKind.True => True,
        JsonValueKind.False => False,
        JsonValueKind.Number => new(e.GetDouble()),
        JsonValueKind.String => new(e.GetString()),
        JsonValueKind.Array => new(e.EnumerateArray().Select(From).ToArray()),
        JsonValueKind.Object => new(Fields(e)),
        _ => Null,
    };

    private static Dictionary<string, Json> Fields(JsonElement e)
    {
        var fields = new Dictionary<string, Json>();
        // A key said twice counts as its last.
        foreach (var p in e.EnumerateObject()) fields[p.Name] = From(p.Value);
        return fields;
    }

    /// <summary>An object of <paramref name="fields"/>, in their order.</summary>
    public static Json Of(params ReadOnlySpan<(string Key, Json Value)> fields)
    {
        var made = new Dictionary<string, Json>(fields.Length);
        foreach (var (key, value) in fields) made[key] = value;
        return new(made);
    }

    public static Json Map(IEnumerable<KeyValuePair<string, Json>> fields) => new(new Dictionary<string, Json>(fields));

    public static Json List(IEnumerable<Json> items) => new(items.ToArray());

    public static implicit operator Json(string? s) => s is null ? Null : new(s);
    public static implicit operator Json(bool b) => b ? True : False;
    public static implicit operator Json(double n) => new(n);
    public static implicit operator Json(int n) => new((double)n);
    // Without these a missing one would become no value at all, not null.
    public static implicit operator Json(bool? b) => b is { } there ? there : Null;
    public static implicit operator Json(double? n) => n is { } there ? there : Null;
    public static implicit operator Json(int? n) => n is { } there ? there : Null;

    public byte[] Utf8(bool pretty = false)
    {
        var buffer = new ArrayBufferWriter<byte>();
        using (var writer = new Utf8JsonWriter(buffer, pretty ? Indented : Compact)) Write(writer, pretty);
        return buffer.WrittenSpan.ToArray();
    }

    private void Write(Utf8JsonWriter w, bool sorted)
    {
        switch (value)
        {
            case bool b: w.WriteBooleanValue(b); break;
            case double n when IsWhole(n): w.WriteNumberValue((long)n); break;
            case double n: w.WriteNumberValue(n); break;
            case string s: w.WriteStringValue(s); break;
            case Json[] items:
                w.WriteStartArray();
                foreach (var item in items) item.Write(w, sorted);
                w.WriteEndArray();
                break;
            case Dictionary<string, Json> fields:
                w.WriteStartObject();
                foreach (var (key, field) in sorted ? fields.OrderBy(f => f.Key, StringComparer.Ordinal) : (IEnumerable<KeyValuePair<string, Json>>)fields)
                {
                    w.WritePropertyName(key);
                    field.Write(w, sorted);
                }
                w.WriteEndObject();
                break;
            default: w.WriteNullValue(); break;
        }
    }

    private static bool IsWhole(double n) => Math.Floor(n) == n && Math.Abs(n) < 9e15;

    public override string ToString() => Encoding.UTF8.GetString(Utf8());

    // MARK: Reading

    /// <summary>The field <paramref name="key"/>; null when there is none, or this is no object.</summary>
    public Json this[string key] => value is Dictionary<string, Json> fields && fields.TryGetValue(key, out var field) ? field : Null;

    public Json this[int index] => value is Json[] items && index >= 0 && index < items.Length ? items[index] : Null;

    /// <summary>The same object with <paramref name="key"/> set.</summary>
    public Json With(string key, Json field)
    {
        var fields = value is Dictionary<string, Json> had ? new Dictionary<string, Json>(had) : [];
        fields[key] = field;
        return new(fields);
    }

    public string? String => value as string;

    /// <summary>The value as text to show, "" for null.</summary>
    public string Str => value switch
    {
        string s => s,
        double n => IsWhole(n) ? ((long)n).ToString(CultureInfo.InvariantCulture) : n.ToString("R", CultureInfo.InvariantCulture),
        bool b => b ? "true" : "false",
        null => "",
        _ => ToString(),
    };

    public double? Double => value as double?;
    public int? Int => value is double n && Math.Abs(n) <= int.MaxValue ? (int)n : null;
    public bool? Bool => value as bool?;
    public IReadOnlyList<Json> Array => value as Json[] ?? [];
    public IReadOnlyDictionary<string, Json> Object => value as Dictionary<string, Json> ?? [];
    public IReadOnlyList<string> Strings => [.. Array.Select(item => item.Str)];
    public bool IsNull => value is null;

    /// <summary>Whether it is there and not empty, zero or false.</summary>
    public bool Truthy => value switch
    {
        null => false,
        bool b => b,
        double n => n != 0 && !double.IsNaN(n),
        string s => s.Length > 0,
        _ => true,
    };

    // MARK: Equality

    public bool Equals(Json? other)
    {
        if (other is null) return false;
        if (ReferenceEquals(this, other)) return true;
        return (value, other.value) switch
        {
            (Json[] a, Json[] b) => a.AsSpan().SequenceEqual(b),
            (Dictionary<string, Json> a, Dictionary<string, Json> b) =>
                a.Count == b.Count && a.All(f => b.TryGetValue(f.Key, out var field) && f.Value.Equals(field)),
            _ => Equals(value, other.value),
        };
    }

    public override bool Equals(object? obj) => Equals(obj as Json);

    public override int GetHashCode() => value switch
    {
        Json[] items => items.Length,
        Dictionary<string, Json> fields => fields.Count,
        null => 0,
        _ => value.GetHashCode(),
    };

    public static bool operator ==(Json? a, Json? b) => a is null ? b is null : a.Equals(b);
    public static bool operator !=(Json? a, Json? b) => !(a == b);
}
