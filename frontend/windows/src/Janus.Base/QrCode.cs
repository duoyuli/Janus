using System.Text;

namespace Janus.Base;

/// <summary>A QR code (ISO/IEC 18004) of some text, as a square of dark and light modules: bytes in UTF-8, error correction level M, in the smallest version that holds them. Windows has nothing that
/// makes one.</summary>
public sealed class QrCode
{
    /// <summary>The correction codewords of each block and how many blocks there are, by version.</summary>
    private static readonly int[] Correcting = [10, 16, 26, 18, 24, 16, 18, 22, 22, 26, 30, 22, 22, 24, 24, 28, 28, 26, 26, 26, 26, 28, 28, 28, 28, 28, 28, 28, 28, 28, 28, 28, 28, 28, 28, 28, 28, 28, 28, 28],
        Blocks = [1, 1, 1, 2, 2, 4, 4, 4, 5, 5, 5, 8, 9, 9, 10, 10, 11, 13, 14, 16, 17, 17, 18, 20, 21, 23, 25, 26, 28, 29, 31, 33, 35, 37, 38, 40, 43, 45, 47, 49];

    private readonly int version;
    private readonly bool[,] dark, set;

    /// <summary>How many modules it is wide and high, without the light margin of four it needs around it.</summary>
    public int Size { get; }

    public bool this[int x, int y] => dark[y, x];

    /// <summary>Null when <paramref name="text"/> is longer than a code holds.</summary>
    public static QrCode? Of(string text)
    {
        var said = Encoding.UTF8.GetBytes(text);
        for (var version = 1; version <= 40; version++)
            if (4 + Counting(version) + said.Length * 8 <= Room(version) * 8) return new(version, Corrected(Coded(said, version), version));
        return null;
    }

    private QrCode(int version, byte[] codewords)
    {
        this.version = version;
        Size = version * 4 + 17;
        (dark, set) = (new bool[Size, Size], new bool[Size, Size]);
        Fixtures();
        Lay(codewords);
        var best = Enumerable.Range(0, 8).MinBy(mask =>
        {
            Turn(mask);
            Format(mask);
            var cost = Cost();
            // Turned twice it is as it was.
            Turn(mask);
            return cost;
        });
        Turn(best);
        Format(best);
    }

    // MARK: What it says

    private static int Counting(int version) => version < 10 ? 8 : 16;

    /// <summary>The modules left for codewords beside what every code of the version has.</summary>
    private static int Free(int version)
    {
        var free = (16 * version + 128) * version + 64;
        if (version >= 2)
        {
            var marks = version / 7 + 2;
            free -= (25 * marks - 10) * marks - 55;
            if (version >= 7) free -= 36;
        }
        return free;
    }

    /// <summary>The codewords for the text and its head.</summary>
    private static int Room(int version) => Free(version) / 8 - Correcting[version - 1] * Blocks[version - 1];

    private static byte[] Coded(byte[] said, int version)
    {
        List<bool> bits = [];
        void Put(int value, int length)
        {
            for (var i = length - 1; i >= 0; i--) bits.Add((value >> i & 1) == 1);
        }
        Put(0b0100, 4);
        Put(said.Length, Counting(version));
        foreach (var b in said) Put(b, 8);
        var room = Room(version) * 8;
        Put(0, Math.Min(4, room - bits.Count));
        Put(0, (8 - bits.Count % 8) % 8);
        for (var fill = 0xEC; bits.Count < room; fill ^= 0xEC ^ 0x11) Put(fill, 8);
        return [.. bits.Chunk(8).Select(eight => (byte)eight.Aggregate(0, (sum, bit) => sum << 1 | (bit ? 1 : 0)))];
    }

    /// <summary>The codewords cut into blocks, each with its correction, one of each block in turn.</summary>
    private static byte[] Corrected(byte[] data, int version)
    {
        var (count, correcting, all) = (Blocks[version - 1], Correcting[version - 1], Free(version) / 8);
        var (shorter, length) = (count - all % count, all / count - correcting);
        var divisor = Divisor(correcting);
        List<byte[]> blocks = [], corrections = [];
        for (int i = 0, at = 0; i < count; i++)
        {
            var block = data[at..(at += length + (i < shorter ? 0 : 1))];
            blocks.Add(block);
            corrections.Add(Remainder(block, divisor));
        }
        List<byte> mixed = [];
        for (var i = 0; i <= length; i++) mixed.AddRange(blocks.Where(b => i < b.Length).Select(b => b[i]));
        for (var i = 0; i < correcting; i++) mixed.AddRange(corrections.Select(c => c[i]));
        return [.. mixed];
    }

    private static byte[] Divisor(int degree)
    {
        var divisor = new byte[degree];
        divisor[^1] = 1;
        byte root = 1;
        for (var i = 0; i < degree; i++, root = Times(root, 2))
            for (var j = 0; j < degree; j++) divisor[j] = (byte)(Times(divisor[j], root) ^ (j + 1 < degree ? divisor[j + 1] : 0));
        return divisor;
    }

    private static byte[] Remainder(byte[] data, byte[] divisor)
    {
        var left = new byte[divisor.Length];
        foreach (var b in data)
        {
            var factor = (byte)(b ^ left[0]);
            for (var i = 0; i < left.Length; i++) left[i] = (byte)((i + 1 < left.Length ? left[i + 1] : 0) ^ Times(divisor[i], factor));
        }
        return left;
    }

    /// <summary>In the field of 256, modulo x⁸+x⁴+x³+x²+1.</summary>
    private static byte Times(byte a, byte b)
    {
        var product = 0;
        for (var i = 7; i >= 0; i--) product = product << 1 ^ (product >> 7) * 0x11D ^ (b >> i & 1) * a;
        return (byte)product;
    }

    // MARK: Where it stands

    private void Fix(int x, int y, bool on)
    {
        if (x < 0 || y < 0 || x >= Size || y >= Size) return;
        (dark[y, x], set[y, x]) = (on, true);
    }

    /// <summary>What every code of the version has: the three corners, the small marks, the lines between and the version; the place of the format is kept.</summary>
    private void Fixtures()
    {
        for (var i = 0; i < Size; i++)
        {
            Fix(6, i, i % 2 == 0);
            Fix(i, 6, i % 2 == 0);
        }
        foreach (var (cx, cy) in new[] { (3, 3), (Size - 4, 3), (3, Size - 4) })
            for (var dy = -4; dy <= 4; dy++)
                for (var dx = -4; dx <= 4; dx++) Fix(cx + dx, cy + dy, Math.Max(Math.Abs(dx), Math.Abs(dy)) is not (2 or 4));
        var marks = Marks();
        for (var i = 0; i < marks.Length; i++)
            for (var j = 0; j < marks.Length; j++)
            {
                if ((i, j) == (0, 0) || (i, j) == (0, marks.Length - 1) || (i, j) == (marks.Length - 1, 0)) continue;
                for (var dy = -2; dy <= 2; dy++)
                    for (var dx = -2; dx <= 2; dx++) Fix(marks[i] + dx, marks[j] + dy, Math.Max(Math.Abs(dx), Math.Abs(dy)) != 1);
            }
        Format(0);
        if (version < 7) return;
        var left = version;
        for (var i = 0; i < 12; i++) left = left << 1 ^ (left >> 11) * 0x1F25;
        var bits = version << 12 | left;
        for (var i = 0; i < 18; i++)
        {
            var (a, b) = (Size - 11 + i % 3, i / 3);
            Fix(a, b, (bits >> i & 1) == 1);
            Fix(b, a, (bits >> i & 1) == 1);
        }
    }

    private int[] Marks()
    {
        if (version == 1) return [];
        var count = version / 7 + 2;
        var step = (version * 8 + count * 3 + 5) / (count * 4 - 4) * 2;
        return [6, .. Enumerable.Range(0, count - 1).Select(i => Size - 7 - i * step).Reverse()];
    }

    /// <summary>The level and the mask, twice.</summary>
    private void Format(int mask)
    {
        // Level M is 00.
        var left = mask;
        for (var i = 0; i < 10; i++) left = left << 1 ^ (left >> 9) * 0x537;
        var bits = (mask << 10 | left) ^ 0x5412;
        bool Bit(int i) => (bits >> i & 1) == 1;
        for (var i = 0; i <= 5; i++) Fix(8, i, Bit(i));
        Fix(8, 7, Bit(6));
        Fix(8, 8, Bit(7));
        Fix(7, 8, Bit(8));
        for (var i = 9; i < 15; i++) Fix(14 - i, 8, Bit(i));
        for (var i = 0; i < 8; i++) Fix(Size - 1 - i, 8, Bit(i));
        for (var i = 8; i < 15; i++) Fix(8, Size - 15 + i, Bit(i));
        Fix(8, Size - 8, true);
    }

    /// <summary>The codewords' bits, two columns at a time from the right, up and down in turn.</summary>
    private void Lay(byte[] codewords)
    {
        var i = 0;
        for (var right = Size - 1; right >= 1; right -= 2)
        {
            if (right == 6) right = 5;
            for (var along = 0; along < Size; along++)
                for (var j = 0; j < 2; j++)
                {
                    var (x, y) = (right - j, (right + 1 & 2) == 0 ? Size - 1 - along : along);
                    if (set[y, x] || i >= codewords.Length * 8) continue;
                    dark[y, x] = (codewords[i >> 3] >> 7 - (i & 7) & 1) == 1;
                    i++;
                }
        }
    }

    private void Turn(int mask)
    {
        for (var y = 0; y < Size; y++)
            for (var x = 0; x < Size; x++)
                dark[y, x] ^= !set[y, x] && mask switch
                {
                    0 => (x + y) % 2,
                    1 => y % 2,
                    2 => x % 3,
                    3 => (x + y) % 3,
                    4 => (x / 3 + y / 2) % 2,
                    5 => x * y % 2 + x * y % 3,
                    6 => (x * y % 2 + x * y % 3) % 2,
                    _ => ((x + y) % 2 + x * y % 3) % 2,
                } == 0;
    }

    /// <summary>How hard it is to read: long runs, blocks of one colour, what looks like a corner, and far more of one colour.</summary>
    private int Cost()
    {
        var (cost, darks) = (0, 0);
        var row = new char[Size];
        foreach (var across in new[] { true, false })
            for (var i = 0; i < Size; i++)
            {
                for (var j = 0; j < Size; j++) row[j] = (across ? dark[i, j] : dark[j, i]) ? '1' : '0';
                var line = new string(row);
                for (int j = 0, run = 0; j < Size; j++)
                {
                    run = j > 0 && line[j] == line[j - 1] ? run + 1 : 1;
                    if (run == 5) cost += 3;
                    else if (run > 5) cost++;
                }
                foreach (var corner in new[] { "00001011101", "10111010000" })
                    for (var at = line.IndexOf(corner, StringComparison.Ordinal); at >= 0; at = line.IndexOf(corner, at + 1, StringComparison.Ordinal)) cost += 40;
                if (across) darks += line.Count(c => c == '1');
            }
        for (var y = 0; y + 1 < Size; y++)
            for (var x = 0; x + 1 < Size; x++)
                if (dark[y, x] == dark[y, x + 1] && dark[y, x] == dark[y + 1, x] && dark[y, x] == dark[y + 1, x + 1]) cost += 3;
        return cost + Math.Abs(darks * 20 - Size * Size * 10) / (Size * Size) * 10;
    }
}
