using BlueOffice.Api.Sessions;
using BlueOffice.Domain;
using BlueOffice.Infrastructure;
using Microsoft.Extensions.Logging.Abstractions;
using Microsoft.Extensions.Options;
using Xunit;

namespace BlueOffice.Tests;

public sealed class BoCliConverterTests
{
    internal static string RepoRoot()
    {
        var dir = new DirectoryInfo(AppContext.BaseDirectory);
        while (dir is not null && !File.Exists(Path.Combine(dir.FullName, "Cargo.toml")))
        {
            dir = dir.Parent;
        }

        return dir?.FullName ?? throw new InvalidOperationException("repo root not found");
    }

    /// <summary>The built bo-cli: <c>BO_CLI</c>, else <c>$CARGO_TARGET_DIR</c> or <c>target/</c> (release, then debug).</summary>
    internal static string? FindCli()
    {
        if (Environment.GetEnvironmentVariable("BO_CLI") is { Length: > 0 } explicitPath && File.Exists(explicitPath))
        {
            return explicitPath;
        }

        var exe = OperatingSystem.IsWindows() ? "bo-cli.exe" : "bo-cli";
        var roots = new[] { Environment.GetEnvironmentVariable("CARGO_TARGET_DIR"), Path.Combine(RepoRoot(), "target") }
            .Where(r => !string.IsNullOrEmpty(r));
        return roots.SelectMany(r => new[] { "release", "debug" }.Select(p => Path.Combine(r!, p, exe)))
            .FirstOrDefault(File.Exists);
    }

    [Fact]
    public async Task RejectsUnsupportedExtension()
    {
        var c = new BoCliConverter(Options.Create(new BoCliOptions()), NullLogger<BoCliConverter>.Instance);
        await Assert.ThrowsAsync<ConversionException>(() =>
            c.ConvertAsync(new MemoryStream([1]), "a.exe", ConversionTarget.Pdf, CancellationToken.None));
    }

    [Fact]
    public async Task ConvertsSampleWithRealCli()
    {
        var cli = FindCli();
        if (cli is null)
        {
            return; // bo-cli not built in this environment (CI builds it before dotnet test).
        }

        var c = new BoCliConverter(Options.Create(new BoCliOptions { ExecutablePath = cli }), NullLogger<BoCliConverter>.Instance);
        await using var input = File.OpenRead(Path.Combine(RepoRoot(), "tests", "corpus", "doc", "phase1-sample.docx"));
        var result = await c.ConvertAsync(input, "phase1-sample.docx", ConversionTarget.Pdf, CancellationToken.None);
        Assert.Equal("phase1-sample.pdf", result.FileName);
        Assert.Equal("%PDF-"u8.ToArray(), result.Content.Take(5).ToArray());
    }

    [Fact]
    public async Task SavesToOdfFilesAreConvertedWithRealCli()
    {
        var cli = FindCli();
        if (cli is null)
        {
            return; // bo-cli not built in this environment (CI builds it before dotnet test).
        }

        // What the editors save for an .odt / .ods / .odp host file becomes that file's type (WOPI PutFile keeps types).
        var c = new BoCliConverter(Options.Create(new BoCliOptions { ExecutablePath = cli }), NullLogger<BoCliConverter>.Instance);
        foreach (var (sample, target) in new[]
        {
            ("doc/phase1-sample.docx", "Báo cáo.odt"),
            ("sheet/cf-1.xlsx", "Số liệu.ods"),
            ("slide/slide-tables-merge.pptx", "Trình chiếu.odp"),
        })
        {
            var path = Path.Combine([RepoRoot(), "tests", "corpus", .. sample.Split('/')]);
            var bytes = await OdfSaving.ForFileAsync(target, await File.ReadAllBytesAsync(path), c, CancellationToken.None);
            var type = OdfSaving.TargetFor(target)!.Value;
            Assert.True(OdfSaving.IsOdf(bytes, type.MediaType()), target);

            // Saved again: already the file's type, written as it is.
            Assert.Same(bytes, await OdfSaving.ForFileAsync(target, bytes, c, CancellationToken.None));
        }
    }

    [Fact]
    public void OdfPackagesAreRecognisedByTheirMimetypeEntry()
    {
        var odt = WopiTests.OdfHead("application/vnd.oasis.opendocument.text", "rest");
        Assert.True(OdfSaving.IsOdf(odt, "application/vnd.oasis.opendocument.text"));
        Assert.False(OdfSaving.IsOdf(odt, "application/vnd.oasis.opendocument.spreadsheet"));
        Assert.False(OdfSaving.IsOdf(WopiTests.OdfHead("application/vnd.oasis.opendocument.text-template"), "application/vnd.oasis.opendocument.text"));
        Assert.False(OdfSaving.IsOdf("PK\u0003\u0004 not a package"u8, "application/vnd.oasis.opendocument.text"));
        Assert.Null(OdfSaving.TargetFor("a.docx"));
        Assert.Equal(ConversionTarget.Odp, OdfSaving.TargetFor("A.ODP"));
    }
}
