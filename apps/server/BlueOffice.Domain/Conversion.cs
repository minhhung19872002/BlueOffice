namespace BlueOffice.Domain;

/// <summary>Target formats supported by the conversion worker (bo-cli).</summary>
public enum ConversionTarget
{
    Pdf,

    /// <summary>OpenDocument text (ODF 1.3), from a word-processing document.</summary>
    Odt,

    /// <summary>OpenDocument spreadsheet, from a workbook.</summary>
    Ods,

    /// <summary>OpenDocument presentation, from a deck.</summary>
    Odp,
}

/// <summary>Extensions and media types of <see cref="ConversionTarget"/>.</summary>
public static class ConversionTargets
{
    /// <summary>File extension without the dot.</summary>
    public static string Extension(this ConversionTarget t) => t switch
    {
        ConversionTarget.Odt => "odt",
        ConversionTarget.Ods => "ods",
        ConversionTarget.Odp => "odp",
        _ => "pdf",
    };

    /// <summary>Media type of the output (ODF 1.3 Part 2, §3.3 mimetype).</summary>
    public static string MediaType(this ConversionTarget t) => t switch
    {
        ConversionTarget.Odt => "application/vnd.oasis.opendocument.text",
        ConversionTarget.Ods => "application/vnd.oasis.opendocument.spreadsheet",
        ConversionTarget.Odp => "application/vnd.oasis.opendocument.presentation",
        _ => "application/pdf",
    };
}

/// <summary>Result of a conversion.</summary>
public sealed record ConversionResult(byte[] Content, string ContentType, string FileName);

/// <summary>Converts documents using the Rust core (headless). Implemented in Infrastructure.</summary>
public interface IDocumentConverter
{
    Task<ConversionResult> ConvertAsync(Stream input, string fileName, ConversionTarget target, CancellationToken ct);
}

/// <summary>Thrown when the input cannot be converted (bad file, unsupported format).</summary>
public sealed class ConversionException(string message) : Exception(message);
