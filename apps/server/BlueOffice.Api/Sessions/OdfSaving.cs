using BlueOffice.Domain;

namespace BlueOffice.Api.Sessions;

/// <summary>
/// Saves to an OpenDocument host file. The editors save OOXML (a .docx / .xlsx / .pptx package) and PutFile cannot change a
/// file's type, so content written back to an .odt / .ods / .odp is converted to that type first (bo-cli, the same ODF
/// writers as "Save as" in the editors). Content that already is the file's OpenDocument type is written as it is.
/// docs/wopi-bluedrive.md §2.
/// </summary>
public static class OdfSaving
{
    /// <summary>The OpenDocument type of a file name, or <c>null</c> for any other file.</summary>
    public static ConversionTarget? TargetFor(string fileName) => Path.GetExtension(fileName).ToLowerInvariant() switch
    {
        ".odt" => ConversionTarget.Odt,
        ".ods" => ConversionTarget.Ods,
        ".odp" => ConversionTarget.Odp,
        _ => null,
    };

    /// <summary>
    /// True when <paramref name="content"/> is an OpenDocument package of <paramref name="mediaType"/>: its first ZIP entry is
    /// the uncompressed <c>mimetype</c> file holding exactly that media type (ODF 1.3 Part 2, §3.3; local file header layout
    /// from the ZIP APPNOTE §4.3.7).
    /// </summary>
    public static bool IsOdf(ReadOnlySpan<byte> content, string mediaType)
    {
        if (content.Length < 30 || !content[..4].SequenceEqual("PK\u0003\u0004"u8))
        {
            return false;
        }

        var method = content[8] | (content[9] << 8);
        var size = content[18] | (content[19] << 8) | (content[20] << 16) | (content[21] << 24);
        var nameLength = content[26] | (content[27] << 8);
        var extraLength = content[28] | (content[29] << 8);
        var start = 30 + nameLength + extraLength;
        var expected = System.Text.Encoding.ASCII.GetBytes(mediaType);
        return method == 0
            && nameLength == 8
            && content.Slice(30, 8).SequenceEqual("mimetype"u8)
            && size == expected.Length
            && content.Length >= start + expected.Length
            && content.Slice(start, expected.Length).SequenceEqual(expected);
    }

    /// <summary>
    /// The bytes to write to <paramref name="fileName"/>: unchanged unless the file is OpenDocument and the content is not
    /// of its type, then converted. Throws <see cref="ConversionException"/> when the content cannot be converted.
    /// </summary>
    public static async Task<byte[]> ForFileAsync(string fileName, byte[] content, IDocumentConverter converter, CancellationToken ct)
    {
        if (TargetFor(fileName) is not { } target || IsOdf(content, target.MediaType()))
        {
            return content;
        }

        // What the editor of each type saves (packages/hosted savedName).
        var source = target switch
        {
            ConversionTarget.Odt => "content.docx",
            ConversionTarget.Ods => "content.xlsx",
            _ => "content.pptx",
        };
        using var input = new MemoryStream(content, writable: false);
        var result = await converter.ConvertAsync(input, source, target, ct);
        if (!IsOdf(result.Content, target.MediaType()))
        {
            throw new ConversionException($"The converted file is not an OpenDocument {target.Extension()} package.");
        }

        return result.Content;
    }
}
