using System.Text.Json;
using System.Text.Json.Nodes;
using BlueOffice.Domain;
using BlueOffice.Infrastructure.Data;
using Microsoft.EntityFrameworkCore;
using Microsoft.Extensions.Caching.Memory;

namespace BlueOffice.Api.BlueAdmin;

/// <summary>One organization setting: key, type, section, default, options (BlueAdmin contract 3.3, 9).</summary>
public sealed record SettingDef(string Key, string Type, string Section, object? Default, string[]? Options = null,
    long? Min = null, long? Max = null, string[]? Tags = null)
{
    /// <summary>Label key (<c>office.set.&lt;key&gt;</c>).</summary>
    public string LabelKey => "office.set." + Key;
}

/// <summary>
/// The organization's BlueOffice policy, per tenant: what BlueAdmin shows and changes at <c>/blueadmin/v1/settings</c>, and what the
/// server enforces (add-ins, BlueScript schedules, macro-enabled uploads, share links) and the apps read at <c>GET /api/org/policy</c>
/// (signatures, default formats). Values are cached 30 seconds per instance.
/// </summary>
public sealed class OrgPolicy(BlueOfficeDbContext db, IMemoryCache cache, TimeProvider time)
{
    /// <summary>Add-ins: <c>ALL</c> of the organization's catalogue, <c>TRUSTED_ONLY</c>, or <c>NONE</c>.</summary>
    public const string Addins = "addins";

    /// <summary>Macro-enabled documents (VBA; BlueOffice never runs VBA): <c>KEEP</c> (open, keep the project), <c>BLOCK_UPLOAD</c>.</summary>
    public const string VbaMacros = "vbaMacros";

    /// <summary>BlueScript: <c>ALLOWED</c>, <c>NO_SCHEDULES</c> (no scheduled runs on the server), <c>DISABLED</c>.</summary>
    public const string BlueScript = "blueScript";

    /// <summary>Digital signatures (PAdES / OOXML): <c>ALLOWED</c> or <c>DISABLED</c>.</summary>
    public const string Signatures = "digitalSignatures";

    /// <summary>Time-stamping authority the apps use for signatures (RFC 3161), or null.</summary>
    public const string TimestampUrl = "signatureTimestampUrl";

    /// <summary>Share links: <c>ANYONE</c>, <c>ORG_ONLY</c> (a signed-in person of the organization), <c>DISABLED</c>.</summary>
    public const string ExternalSharing = "externalSharing";

    /// <summary>Longest life of a new share link in days; 0 = no limit.</summary>
    public const string LinkMaxDays = "linkMaxDays";

    /// <summary>Format of new documents: <c>DOCX</c> or <c>ODT</c>.</summary>
    public const string DefaultDocFormat = "defaultDocFormat";

    /// <summary>Format of new workbooks: <c>XLSX</c> or <c>ODS</c>.</summary>
    public const string DefaultSheetFormat = "defaultSheetFormat";

    /// <summary>Format of new presentations: <c>PPTX</c> or <c>ODP</c>.</summary>
    public const string DefaultSlideFormat = "defaultSlideFormat";

    /// <summary>Sections in display order.</summary>
    public static readonly string[] Sections = ["addins", "macros", "signing", "sharing", "formats"];

    /// <summary>Every setting, in display order.</summary>
    public static readonly IReadOnlyList<SettingDef> Defs =
    [
        new(Addins, "enum", "addins", "ALL", ["ALL", "TRUSTED_ONLY", "NONE"], Tags: ["security"]),
        new(VbaMacros, "enum", "macros", "KEEP", ["KEEP", "BLOCK_UPLOAD"], Tags: ["security"]),
        new(BlueScript, "enum", "macros", "ALLOWED", ["ALLOWED", "NO_SCHEDULES", "DISABLED"], Tags: ["security"]),
        new(Signatures, "enum", "signing", "ALLOWED", ["ALLOWED", "DISABLED"]),
        new(TimestampUrl, "url", "signing", null),
        new(ExternalSharing, "enum", "sharing", "ANYONE", ["ANYONE", "ORG_ONLY", "DISABLED"], Tags: ["security"]),
        new(LinkMaxDays, "int", "sharing", 0L, Min: 0, Max: 3650, Tags: ["security"]),
        new(DefaultDocFormat, "enum", "formats", "DOCX", ["DOCX", "ODT"]),
        new(DefaultSheetFormat, "enum", "formats", "XLSX", ["XLSX", "ODS"]),
        new(DefaultSlideFormat, "enum", "formats", "PPTX", ["PPTX", "ODP"]),
    ];

    /// <summary>The policy of the scope's tenant (tenant <c>""</c> outside BlueID).</summary>
    public Task<OrgPolicyValues> CurrentAsync(CancellationToken ct) => ForTenantAsync(db.CurrentTenantId ?? "", ct);

    /// <summary>The policy of a tenant.</summary>
    public async Task<OrgPolicyValues> ForTenantAsync(string tenant, CancellationToken ct)
    {
        if (cache.TryGetValue(CacheKey(tenant), out OrgPolicyValues? cached) && cached is not null)
        {
            return cached;
        }

        var row = await db.OrgSettings.IgnoreQueryFilters().AsNoTracking().FirstOrDefaultAsync(x => x.TenantId == tenant, ct);
        var values = OrgPolicyValues.From(row);
        cache.Set(CacheKey(tenant), values, TimeSpan.FromSeconds(30));
        return values;
    }

    /// <summary>Writes changed values (already validated) of the scope's tenant; returns the new policy.</summary>
    public async Task<OrgPolicyValues> WriteAsync(string tenant, IReadOnlyDictionary<string, object?> changes, string? by, CancellationToken ct)
    {
        var row = await db.OrgSettings.IgnoreQueryFilters().FirstOrDefaultAsync(x => x.TenantId == tenant, ct);
        if (row is null)
        {
            row = new OrgSetting { TenantId = tenant };
            db.OrgSettings.Add(row);
        }

        var obj = JsonNode.Parse(row.Values) as JsonObject ?? [];
        foreach (var (key, value) in changes)
        {
            obj[key] = value is null ? null : JsonSerializer.SerializeToNode(value);
        }

        row.Values = obj.ToJsonString();
        row.Version++;
        row.UpdatedAt = time.GetUtcNow().UtcDateTime;
        row.UpdatedBy = by;
        await db.SaveChangesAsync(ct);
        cache.Remove(CacheKey(tenant));
        return OrgPolicyValues.From(row);
    }

    private static string CacheKey(string tenant) => "org-policy:" + tenant;
}

/// <summary>A tenant's policy values (defaults filled in).</summary>
public sealed class OrgPolicyValues
{
    private readonly Dictionary<string, object?> _values;

    private OrgPolicyValues(Dictionary<string, object?> values, int version)
    {
        _values = values;
        Version = version;
    }

    /// <summary>Version of the stored row (0 = defaults).</summary>
    public int Version { get; }

    /// <summary>All values by key.</summary>
    public IReadOnlyDictionary<string, object?> All => _values;

    /// <summary>Value of an enum / url setting.</summary>
    public string? Text(string key) => _values.GetValueOrDefault(key) as string;

    /// <summary>Value of an int setting.</summary>
    public long Number(string key) => _values.GetValueOrDefault(key) is long l ? l : 0;

    /// <summary>Add-ins may be listed and installed (trusted only when <c>TRUSTED_ONLY</c>).</summary>
    public bool AddinAllowed(bool trusted) => Text(OrgPolicy.Addins) switch
    {
        "NONE" => false,
        "TRUSTED_ONLY" => trusted,
        _ => true,
    };

    /// <summary>The server may run scheduled BlueScript.</summary>
    public bool ScheduledScriptsAllowed => Text(OrgPolicy.BlueScript) == "ALLOWED";

    /// <summary>Macro-enabled OOXML uploads are refused.</summary>
    public bool BlockMacroUploads => Text(OrgPolicy.VbaMacros) == "BLOCK_UPLOAD";

    /// <summary>Share link policy.</summary>
    public string ExternalSharing => Text(OrgPolicy.ExternalSharing) ?? "ANYONE";

    /// <summary>Canonical text of the values (ETag).</summary>
    public string Canonical => string.Join('\n', OrgPolicy.Defs.Select(d => d.Key + "=" + JsonSerializer.Serialize(_values.GetValueOrDefault(d.Key))));

    /// <summary>Values of a stored row (unknown keys dropped, bad values back to the default).</summary>
    public static OrgPolicyValues From(OrgSetting? row)
    {
        var values = OrgPolicy.Defs.ToDictionary(d => d.Key, d => d.Default);
        if (row is not null && JsonNode.Parse(row.Values) is JsonObject obj)
        {
            foreach (var def in OrgPolicy.Defs)
            {
                if (obj.TryGetPropertyValue(def.Key, out var node) && Parse(def, node) is (true, var value))
                {
                    values[def.Key] = value;
                }
            }
        }

        return new OrgPolicyValues(values, row?.Version ?? 0);
    }

    /// <summary>Checks one value sent by BlueAdmin against its definition.</summary>
    public static (bool Ok, object? Value) Parse(SettingDef def, JsonNode? node)
    {
        if (node is null)
        {
            return def.Type == "url" ? (true, null) : (false, null);
        }

        var el = JsonSerializer.SerializeToElement(node);
        switch (def.Type)
        {
            case "enum" when el.ValueKind == JsonValueKind.String && def.Options!.Contains(el.GetString(), StringComparer.Ordinal):
                return (true, el.GetString());
            case "int" when el.ValueKind == JsonValueKind.Number && el.TryGetInt64(out var n) && n >= (def.Min ?? long.MinValue) && n <= (def.Max ?? long.MaxValue):
                return (true, n);
            case "bool" when el.ValueKind is JsonValueKind.True or JsonValueKind.False:
                return (true, el.GetBoolean());
            case "url" when el.ValueKind == JsonValueKind.String:
                var s = el.GetString()!;
                if (s.Length == 0)
                {
                    return (true, null);
                }

                return s.Length <= 2000 && Uri.TryCreate(s, UriKind.Absolute, out var u) && (u.Scheme == Uri.UriSchemeHttps || u.Scheme == Uri.UriSchemeHttp)
                    ? (true, s)
                    : (false, null);
            default:
                return (false, null);
        }
    }
}

/// <summary><c>GET /api/org/policy</c>: what the apps read of the organization's policy.</summary>
public static class OrgPolicyEndpoints
{
    /// <summary>Maps the endpoint.</summary>
    public static void MapOrgPolicy(this IEndpointRouteBuilder app) =>
        app.MapGet("/api/org/policy", async (OrgPolicy policy, CancellationToken ct) =>
        {
            var v = await policy.CurrentAsync(ct);
            return Results.Ok(new
            {
                addins = v.Text(OrgPolicy.Addins),
                vbaMacros = v.Text(OrgPolicy.VbaMacros),
                blueScript = v.Text(OrgPolicy.BlueScript),
                digitalSignatures = v.Text(OrgPolicy.Signatures),
                signatureTimestampUrl = v.Text(OrgPolicy.TimestampUrl),
                externalSharing = v.ExternalSharing,
                linkMaxDays = v.Number(OrgPolicy.LinkMaxDays),
                defaultFormats = new
                {
                    doc = v.Text(OrgPolicy.DefaultDocFormat)!.ToLowerInvariant(),
                    sheet = v.Text(OrgPolicy.DefaultSheetFormat)!.ToLowerInvariant(),
                    slide = v.Text(OrgPolicy.DefaultSlideFormat)!.ToLowerInvariant(),
                },
            });
        }).RequireAuthorization(Auth.AuthSetup.UserPolicy);
}
