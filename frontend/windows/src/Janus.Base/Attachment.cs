namespace Janus.Base;

/// <summary>A picture that goes with a message: a file of a type the agents' models take, small enough for them.</summary>
public sealed class Attachment
{
    /// <summary>At most this many with one message: the server refuses more.</summary>
    public const int Most = 10;
    /// <summary>What the models accept, before base64: 5 MB of that for Claude.</summary>
    public const int MaxBytes = 3_750_000;

    private readonly string type;

    private Attachment(byte[] data, string name, string type) => (Data, Name, this.type) = (data, name, type);

    public byte[] Data { get; }
    public string Name { get; }

    public Json Json => Json.Of(("data", Convert.ToBase64String(Data)), ("name", Name), ("mimeType", type));

    /// <summary>The file as it is; null when it has to be made into another first.</summary>
    public static Attachment? Of(byte[] data, string name) => data.Length <= MaxBytes && Kind(data) is { } type ? new(data, name, type) : null;

    /// <summary>What an image file is, by its first bytes; null when it is none the server takes.</summary>
    private static string? Kind(ReadOnlySpan<byte> data) =>
        data.StartsWith((ReadOnlySpan<byte>)[0x89, 0x50, 0x4E, 0x47]) ? "image/png"
        : data.StartsWith((ReadOnlySpan<byte>)[0xFF, 0xD8, 0xFF]) ? "image/jpeg"
        : data.StartsWith("GIF8"u8) ? "image/gif"
        : data.StartsWith("RIFF"u8) && data.Length >= 12 && data[8..12].SequenceEqual("WEBP"u8) ? "image/webp"
        : null;
}
