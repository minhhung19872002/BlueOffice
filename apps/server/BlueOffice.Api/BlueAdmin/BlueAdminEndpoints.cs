using System.Text.Json.Nodes;
using BlueOffice.Api.Audit;
using BlueOffice.Api.Common;
using BlueOffice.Api.Sessions;
using BlueOffice.Domain;
using BlueOffice.Infrastructure.Data;
using Microsoft.EntityFrameworkCore;
using Microsoft.Extensions.Diagnostics.HealthChecks;

namespace BlueOffice.Api.BlueAdmin;

/// <summary>Where BlueAdmin's links point (section 12).</summary>
public sealed class BlueAdminOptions
{
    /// <summary>Public address of the BlueOffice web app (dev <c>http://localhost:5310</c>).</summary>
    public string WebUrl { get; set; } = "http://localhost:5310";

    /// <summary>
    /// Address of BlueAdmin's API (contract 2.5, e.g. <c>https://admin.blue.test</c>): the organization's custom app tiles come from
    /// <c>{ApiUrl}/api/launcher/tiles</c>. Empty: no tiles.
    /// </summary>
    public string? ApiUrl { get; set; }

    /// <summary>BlueAdmin's resource identifier at BlueID (<c>BID_RESOURCE_ADMIN</c>), the target of the <c>launcher.read</c> exchange.</summary>
    public string? Resource { get; set; }
}

/// <summary>
/// <c>/blueadmin/v1</c> (BlueAdmin contract 1.0): summary (4), cards and offboarding (5, 6, 8), domains (7), settings (9), reports (10),
/// audit (11), links (12), health (13). Only mapped when BlueID is configured.
/// </summary>
public static class BlueAdminEndpoints
{
    /// <summary>Maps the contract.</summary>
    public static void MapBlueAdmin(this IEndpointRouteBuilder app)
    {
        var g = app.MapGroup(BlueAdminContract.Prefix).AddEndpointFilter<BlueAdminErrorFilter>().DisableAntiforgery();
        g.MapGet("/summary", SummaryAsync);
        g.MapGet("/health", HealthAsync);
        g.MapGet("/links", (HttpContext ctx, BlueAdminOptions o) =>
        {
            var lang = BlueAdminText.Language(ctx);
            return BlueAdminContract.Ok(new
            {
                items = new[]
                {
                    // BlueOffice has no separate administration site: BlueAdmin is where it is administered.
                    new DeepLink("admin_center", "office.link.adminCenter", BlueAdminText.Get("office.link.adminCenter", lang), Url: o.WebUrl.TrimEnd('/') + "/"),
                },
            });
        });

        // BlueOffice needs no DNS record of its own (contract 7).
        g.MapGet("/domains/{domain}/records", (string domain) => BlueAdminContract.Ok(new { items = Array.Empty<object>() }));
        g.MapGet("/settings", SettingsAsync);
        g.MapPatch("/settings", PatchSettingsAsync);
        g.MapBlueAdminUsers();
        g.MapBlueAdminReports();
        g.MapBlueAdminFeedback();
    }

    private static async Task<IResult> SummaryAsync(HttpContext ctx, BlueOfficeDbContext db, OrgPolicy policy, SessionStore sessions, CancellationToken ct)
    {
        var lang = BlueAdminText.Language(ctx);
        string T(string key) => BlueAdminText.Get(key, lang);
        var since = DateTime.UtcNow.AddDays(-30);
        var people = await db.Users.Where(u => u.DeletedAt == null).Select(u => new { u.Id, u.Subject, u.LastSeenAt }).ToListAsync(ct);
        var active = people.Count(u => u.LastSeenAt >= since);
        var documents = await db.Files.CountAsync(f => !f.IsDeleted, ct);
        var storage = await db.FileVersions.SumAsync(v => (long?)v.Size, ct) ?? 0;
        var ids = people.SelectMany(u => new[] { u.Id.ToString(), u.Subject }).ToHashSet(StringComparer.Ordinal);
        var open = sessions.All.Count(s => s.ExpiresAt > DateTime.UtcNow && ids.Contains(s.User.Id));

        object Metric(string key, long value, string unit) => new { key, labelKey = "office.summary." + key, label = T("office.summary." + key), value, unit };
        var metrics = new[]
        {
            Metric("activeUsers", active, "count"),
            Metric("documents", documents, "count"),
            Metric("storageUsed", storage, "bytes"),
            Metric("openSessions", open, "count"),
        };

        var v = await policy.CurrentAsync(ct);
        var actions = new List<object>();
        void Action(string code, string severity, string key, long count, object target) => actions.Add(new
        {
            code,
            severity,
            titleKey = key,
            title = T(key),
            descriptionKey = key + ".help",
            description = T(key + ".help"),
            count,
            deepLink = (string?)null,
            target,
        });

        if (v.Text(OrgPolicy.Addins) == "ALL" && await db.Addins.CountAsync(a => a.Enabled && !a.Trusted, ct) is > 0 and var untrusted)
        {
            Action("OFFICE_UNTRUSTED_ADDINS", "WARNING", "office.action.untrustedAddins", untrusted, new { type = "setting", id = OrgPolicy.Addins });
        }

        var gone = await db.Users.Where(u => u.DeletedAt != null || u.Disabled).Select(u => u.Id).ToListAsync(ct);
        if (gone.Count > 0 && await db.Files.CountAsync(f => !f.IsDeleted && gone.Contains(f.OwnerId), ct) is > 0 and var orphaned)
        {
            Action("OFFICE_DOCUMENTS_OF_LEAVERS", "WARNING", "office.action.leaverDocuments", orphaned, new { type = "tenant", id = BlueAdminCaller.Of(ctx).Tenant });
        }

        var now = DateTime.UtcNow;
        if (v.ExternalSharing == "ANYONE"
            && await db.Shares.CountAsync(s => s.LinkToken != null && (s.ExpiresAt == null || s.ExpiresAt > now), ct) is > 0 and var links)
        {
            Action("OFFICE_ANYONE_LINKS", "INFO", "office.action.anyoneLinks", links, new { type = "setting", id = OrgPolicy.ExternalSharing });
        }

        if (v.Text(OrgPolicy.Signatures) == "ALLOWED" && v.Text(OrgPolicy.TimestampUrl) is null)
        {
            Action("OFFICE_SIGNATURES_WITHOUT_TIMESTAMP", "INFO", "office.action.noTimestamp", 1, new { type = "setting", id = OrgPolicy.TimestampUrl });
        }

        return BlueAdminContract.Ok(new { product = BlueAdminContract.Product, metrics, actions, generatedAt = DateTime.UtcNow });
    }

    private static async Task<IResult> HealthAsync(HttpContext ctx, HealthCheckService health, CancellationToken ct)
    {
        var lang = BlueAdminText.Language(ctx);
        var now = DateTime.UtcNow;
        var report = await health.CheckHealthAsync(c => c.Tags.Contains(HealthAndTelemetry.ReadyTag), ct);
        var components = new List<HealthComponent> { Component("api", "OPERATIONAL") };
        foreach (var (name, entry) in report.Entries)
        {
            var key = name switch
            {
                "database" => "database",
                "object-store" => "storage",
                "redis" => "coordination",
                _ => null,
            };
            if (key is not null)
            {
                components.Add(Component(key, entry.Status switch
                {
                    HealthStatus.Healthy => "OPERATIONAL",
                    HealthStatus.Degraded => "DEGRADED",
                    _ => "INTERRUPTED",
                }));
            }
        }

        // Co-authoring runs inside the api (its shared leases are the coordination component).
        components.Add(Component("coAuthoring", "OPERATIONAL"));
        var statuses = components.Select(c => c.Status).ToList();
        var overall = statuses.Contains("INTERRUPTED") ? "INTERRUPTED" : statuses.Contains("DEGRADED") ? "DEGRADED" : "OPERATIONAL";
        return BlueAdminContract.Ok(new { status = overall, components, checkedAt = now });

        HealthComponent Component(string key, string status) =>
            new(key, "office.health." + key, BlueAdminText.Get("office.health." + key, lang), status, now);
    }

    /// <summary>Section 13 component.</summary>
    public sealed record HealthComponent(string Key, string LabelKey, string Label, string Status, DateTime CheckedAt);

    private static async Task<IResult> SettingsAsync(HttpContext ctx, OrgPolicy policy, CancellationToken ct)
    {
        var doc = Settings(ctx, await policy.CurrentAsync(ct));
        ctx.Response.Headers.ETag = doc.Etag;
        return BlueAdminContract.Ok(doc);
    }

    private static async Task<IResult> PatchSettingsAsync(HttpContext ctx, PatchValues? body, OrgPolicy policy, AuditService audit, CancellationToken ct)
    {
        var caller = BlueAdminCaller.Of(ctx);
        caller.DemandWrite();
        var current = await policy.CurrentAsync(ct);
        var doc = Settings(ctx, current);
        BlueAdminContract.CheckIfMatch(ctx.Request, doc.Etag);
        var errors = new List<(string, string)>();
        var changes = new Dictionary<string, object?>();
        foreach (var (key, value) in body?.Values ?? [])
        {
            if (OrgPolicy.Defs.FirstOrDefault(d => d.Key == key) is not { } def)
            {
                errors.Add(("field_unknown", key));
                continue;
            }

            var (ok, parsed) = OrgPolicyValues.Parse(def, JsonNode.Parse(value.GetRawText()));
            if (!ok)
            {
                errors.Add(("field_invalid", key));
            }
            else if (!Equals(parsed, current.All[key]))
            {
                changes[key] = parsed;
            }
        }

        if (errors.Count > 0)
        {
            throw BlueAdminException.Validation(errors);
        }

        if (changes.Count > 0)
        {
            current = await policy.WriteAsync(caller.Tenant, changes, caller.Sub, ct);
            foreach (var (key, value) in changes)
            {
                await audit.RecordAsync(AuditAction.AdminSettings, ResourceKind.Tenant, caller.Tenant, caller.Sub ?? "",
                    ctx.User.FindFirst("name")?.Value, $"{key}={value ?? "null"}", null, ct);
            }
        }

        doc = Settings(ctx, current);
        ctx.Response.Headers.ETag = doc.Etag;
        return BlueAdminContract.Ok(doc);
    }

    private static SettingsDto Settings(HttpContext ctx, OrgPolicyValues v)
    {
        var lang = BlueAdminText.Language(ctx);
        string T(string key) => BlueAdminText.Get(key, lang);
        var editable = BlueAdminCaller.Of(ctx).CanWrite;
        var sections = OrgPolicy.Sections.Select(k => new FieldGroup(k, "office.set.section." + k, T("office.set.section." + k))).ToList();
        var fields = OrgPolicy.Defs.Select(d => new FieldDescriptor(
            d.Key, d.Type, d.LabelKey, T(d.LabelKey), v.All[d.Key], editable,
            d.LabelKey + ".help", T(d.LabelKey + ".help"),
            Required: d.Type != "url",
            Group: d.Section,
            Constraints: d.Options is not null
                ? new FieldConstraints(Options: d.Options.Select(o => new FieldOption(o, $"{d.LabelKey}.{o}", T($"{d.LabelKey}.{o}"))).ToList())
                : d.Type == "int" ? new FieldConstraints(Min: d.Min, Max: d.Max) : d.Type == "url" ? new FieldConstraints(MaxLength: 2000) : null,
            Tags: d.Tags)).ToList();
        return new SettingsDto(BlueAdminContract.Product, BlueAdminContract.Etag("settings:" + v.Canonical), sections, fields, []);
    }

    /// <summary>Section 9.</summary>
    public sealed record SettingsDto(string Product, string Etag, IReadOnlyList<FieldGroup> Sections, IReadOnlyList<FieldDescriptor> Fields, IReadOnlyList<DeepLink> Links);
}
