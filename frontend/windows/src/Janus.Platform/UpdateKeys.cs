using System.Security.Cryptography;

namespace Janus.Platform;

/// <summary>The public keys Windows' part of a release's list of files is signed with (scripts/update_signing.py): the one in use, and the spare that takes its place
/// if that one is lost or known to others. ECDSA P-256: .NET and macOS both come with it.</summary>
public sealed class UpdateKeys
{
    private readonly IReadOnlyList<byte[]> keys;

    /// <param name="keys">Each as SubjectPublicKeyInfo in base64.</param>
    public UpdateKeys(params IEnumerable<string> keys)
    {
        this.keys = [.. keys.Select(Convert.FromBase64String)];
        foreach (var key in this.keys)
        {
            using var read = Read(key);
        }
    }

    /// <summary>Whether <paramref name="signature"/> is one of these keys' of exactly <paramref name="said"/>.</summary>
    public bool Signed(byte[] said, byte[] signature) => keys.Any(key =>
    {
        using var read = Read(key);
        return read.VerifyData(said, signature, HashAlgorithmName.SHA256, DSASignatureFormat.Rfc3279DerSequence);
    });

    private static ECDsa Read(byte[] key)
    {
        var read = ECDsa.Create();
        read.ImportSubjectPublicKeyInfo(key, out var length);
        if (length == key.Length && read.ExportParameters(false).Curve.Oid.Value == "1.2.840.10045.3.1.7") return read;
        read.Dispose();
        throw new CryptographicException("not a P-256 key");
    }
}
