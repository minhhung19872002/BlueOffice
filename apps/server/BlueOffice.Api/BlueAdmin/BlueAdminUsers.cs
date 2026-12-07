using System.Net.WebSockets;
using System.Text.Json;
using BlueID.AspNetCore;
using BlueOffice.Api.Audit;
using BlueOffice.Api.Auth;
using BlueOffice.Api.Collab;
using BlueOffice.Api.Sessions;
using BlueOffice.Domain;
using BlueOffice.Infrastructure.Data;
using Microsoft.EntityFrameworkCore;
using Microsoft.Extensions.Caching.Memory;

namespace BlueOffice.Api.BlueAdmin;

/// <summary>
/// Contract sections 5, 6, 8: BlueOffice's card of a person, provisioning state, offboarding steps and their operations.
/// </summary>
public static class BlueAdminUsers
{
    /// <summary>Offboarding step ids (contract 6.1), in display order.</summary>
    public static readonly string[] Steps =
        ["transferDocuments", "revokeSessions", "revokeSharingLinks", "stopScheduledScripts", "removeAddins", "blockAccess"];

    /// <summary>Maps the routes on the contract's group.</summary>
    public static void MapBlueAdminUsers(this RouteGroupBuilder g)
    {
        g.MapGet("/users/{sub}/card", async (string sub, HttpContext ctx, BlueOfficeDbContext db, SessionStore sessions, CancellationToken ct) =>
        {
            var card = await CardAsync(ctx, db, sessions, await PersonAsync(ctx, db, sub, ct), sub, ct);
            ctx.Response.Headers.ETag = card.Etag;
            return BlueAdminContract.Ok(card);
        });

        g.MapPatch("/users/{sub}/card", async (string sub, PatchValues? body, HttpContext ctx, BlueOfficeDbContext db, SessionStore sessions,
            RoomManager rooms, IMemoryCache cache, AuditService audit, CancellationToken ct) =>
        {
            var caller = BlueAdminCaller.Of(ctx);
            caller.DemandWrite();
            var user = await PersonAsync(ctx, db, sub, ct) ?? throw BlueAdminException.NotFound("user_not_found");
            var current = await CardAsync(ctx, db, sessions, user, sub, ct);
            BlueAdminContract.CheckIfMatch(ctx.Request, current.Etag);
            var values = body?.Values ?? [];
            var errors = new List<(string, string)>();
            bool? access = null;
            foreach (var (key, value) in values)
            {
                var field = current.Fields.FirstOrDefault(f => f.Key == key);
                if (field is null)
                {
                    errors.Add(("field_unknown", key));
                }
                else if (!field.Editable)
                {
                    errors.Add(("field_read_only", key));
                }
                else if (value.ValueKind is not (JsonValueKind.True or JsonValueKind.False))
                {
                    errors.Add(("field_invalid", key));
                }
                else
                {
                    access = value.GetBoolean();
                }
            }

            if (errors.Count > 0)
            {
                throw BlueAdminException.Validation(errors);
            }

            if (access is { } allowed && allowed == user.AccessBlocked)
            {
                user.AccessBlocked = !allowed;
                await db.SaveChangesAsync(ct);
                UserAccess.Forget(cache, user.TenantId, user.Subject);
                if (!allowed)
                {
                    EndSessions(sessions, rooms, user);
                }

                await audit.RecordAsync(AuditAction.AdminUser, ResourceKind.User, user.Subject, caller.Sub ?? "", Name(ctx),
                    $"officeAccess={allowed.ToString().ToLowerInvariant()}", null, ct);
            }

            var card = await CardAsync(ctx, db, sessions, user, sub, ct);
            ctx.Response.Headers.ETag = card.Etag;
            return BlueAdminContract.Ok(card);
        });

        g.MapGet("/users/{sub}/provisioning", async (string sub, HttpContext ctx, BlueOfficeDbContext db, CancellationToken ct) =>
        {
            var user = await PersonAsync(ctx, db, sub, ct);
            var (state, since, detailKey) = State(ctx, user);
            var lang = BlueAdminText.Language(ctx);
            return BlueAdminContract.Ok(new { state, since, detailKey, detail = detailKey is null ? null : BlueAdminText.Get(detailKey, lang) });
        });

        g.MapGet("/users/{sub}/offboarding", async (string sub, HttpContext ctx, BlueOfficeDbContext db, CancellationToken ct) =>
        {
            // A person of BlueID who never opened BlueOffice still gets the steps (contract 5.1, 6.1): there is just nothing to move.
            var user = await PersonAsync(ctx, db, sub, ct);
            var documents = user is null ? 0 : await db.Files.CountAsync(f => f.OwnerId == user.Id && !f.IsDeleted, ct);
            var folders = user is null ? 0 : await db.Folders.CountAsync(f => f.OwnerId == user.Id && !f.IsDeleted, ct);
            var t = Texts(ctx);
            object Step(string id, bool selected, bool destructive, params FieldDescriptor[] parameters) => new
            {
                id,
                titleKey = $"office.off.{id}",
                title = t($"office.off.{id}"),
                descriptionKey = $"office.off.{id}.help",
                description = id == "transferDocuments"
                    ? t($"office.off.{id}.help") + " " + string.Format(System.Globalization.CultureInfo.InvariantCulture, t("office.off.transferDocuments.count"), documents, folders)
                    : t($"office.off.{id}.help"),
                defaultSelected = selected,
                destructive,
                requires = Array.Empty<string>(),
                conflicts = Array.Empty<string>(),
                parameters,
            };
            return BlueAdminContract.Ok(new
            {
                steps = new[]
                {
                    Step("transferDocuments", true, false,
                        new FieldDescriptor("transferTo", "user", "office.off.transferTo", t("office.off.transferTo"), null, true, Required: true)),
                    Step("revokeSessions", true, false),
                    Step("revokeSharingLinks", false, true),
                    Step("stopScheduledScripts", true, false),
                    Step("removeAddins", false, false),
                    Step("blockAccess", true, false),
                },
            });
        });

        g.MapPost("/users/{sub}/offboarding", async (string sub, OffboardingRequest? body, HttpContext ctx, BlueOfficeDbContext db,
            SessionStore sessions, RoomManager rooms, IMemoryCache cache, AuditService audit, TimeProvider time,
            IServiceProvider services, CancellationToken ct) =>
        {
            var caller = BlueAdminCaller.Of(ctx);
            caller.DemandWrite();
            // Never signed in to BlueOffice (but known to BlueID): steps run on an empty record — nothing to do is SKIPPED, and
            // blockAccess keeps the record so the block holds from the first sign-in.
            var user = await PersonAsync(ctx, db, sub, ct);
            var known = user is not null;
            user ??= new User { TenantId = caller.Tenant, Subject = sub, CreatedAt = time.GetUtcNow().UtcDateTime };
            var steps = body?.Steps ?? [];
            if (steps.Count == 0)
            {
                throw BlueAdminException.Validation([("field_required", "steps")]);
            }

            if (steps.FirstOrDefault(s => !Steps.Contains(s.Id)) is { } unknown)
            {
                throw new BlueAdminException(404, "step_not_found", "error.step_not_found", [new("step_not_found", unknown.Id)]);
            }

            var dryRun = body!.DryRun;
            var now = time.GetUtcNow().UtcDateTime;
            if (!dryRun && body.RequestId is { Length: > 0 } requestId)
            {
                var since = now.AddHours(-24);
                var earlier = await db.AdminOperations.AsNoTracking()
                    .FirstOrDefaultAsync(o => o.RequestId == requestId && o.Subject == user.Subject && o.CreatedAt >= since, ct);
                if (earlier is not null)
                {
                    return BlueAdminContract.Ok(new { results = JsonDocument.Parse(earlier.Results).RootElement, operation = (object?)null });
                }
            }

            var t = Texts(ctx);
            var run = new Offboarding(db, sessions, rooms, cache, audit, services, user, known, caller, Name(ctx), now, dryRun, t);
            var results = new List<StepResult>();
            foreach (var id in Steps)
            {
                if (steps.FirstOrDefault(s => s.Id == id) is { } step)
                {
                    results.Add(await run.RunAsync(step, ct));
                }
            }

            if (!dryRun)
            {
                var failed = results.Count(r => r.Status == "FAILED");
                db.AdminOperations.Add(new AdminOperation
                {
                    Id = "op_" + Guid.NewGuid().ToString("N"),
                    Kind = "offboarding",
                    RequestId = body.RequestId,
                    Subject = user.Subject,
                    Status = failed == 0 ? "SUCCEEDED" : failed == results.Count ? "FAILED" : "PARTIAL",
                    Progress = 100,
                    Results = JsonSerializer.Serialize(results, BlueAdminContract.Json),
                    CreatedAt = now,
                    UpdatedAt = now,
                });
                await db.SaveChangesAsync(ct);
            }

            return BlueAdminContract.Ok(new { results, operation = (object?)null });
        });

        g.MapGet("/operations/{id}", async (string id, BlueOfficeDbContext db, CancellationToken ct) =>
        {
            var op = await db.AdminOperations.AsNoTracking().FirstOrDefaultAsync(o => o.Id == id, ct)
                ?? throw BlueAdminException.NotFound("operation_not_found");
            return BlueAdminContract.Ok(new
            {
                id = op.Id,
                kind = op.Kind,
                status = op.Status,
                createdAt = op.CreatedAt,
                updatedAt = op.UpdatedAt,
                progress = op.Progress,
                results = JsonDocument.Parse(op.Results).RootElement,
            });
        });
    }

    /// <summary>The person by BlueID <c>sub</c> in the caller's tenant (query filter), or null when BlueOffice has never seen them.</summary>
    private static async Task<User?> PersonAsync(HttpContext ctx, BlueOfficeDbContext db, string sub, CancellationToken ct)
    {
        var user = await db.Users.FirstOrDefaultAsync(u => u.Subject == sub, ct);
        if (user is not null)
        {
            return user;
        }

        // Never signed in to BlueOffice: ask BlueID's directory whether the person exists in this tenant (contract 5.1).
        if (ctx.RequestServices.GetService<IBlueIdTenants>() is { } tenants)
        {
            try
            {
                if (await tenants.Directory(BlueAdminCaller.Of(ctx).Tenant).GetUserAsync(sub, ct) is null)
                {
                    throw BlueAdminException.NotFound("user_not_found");
                }
            }
            catch (BlueIdException)
            {
                // Directory not readable (scope not granted, BlueID down): the person is reported as waiting for a first sign-in.
            }
            catch (HttpRequestException)
            {
            }
        }

        return null;
    }

    private static (string State, DateTime? Since, string? DetailKey) State(HttpContext ctx, User? user)
    {
        if (user is null)
        {
            return ("PENDING", null, "office.prov.waitingForSignIn");
        }

        if (user.DeletedAt is { } deleted)
        {
            return ("DELETED", deleted, null);
        }

        if (user.Disabled || user.AccessBlocked)
        {
            return ("DISABLED", null, user.AccessBlocked ? "office.prov.blocked" : null);
        }

        var licences = ctx.RequestServices.GetService<BlueIdSettings>()?.Licenses ?? [];
        if (user.Licenses is { } lic && !lic.Split(' ', StringSplitOptions.RemoveEmptyEntries).Any(licences.Contains))
        {
            return ("NOT_LICENSED", null, null);
        }

        return ("PROVISIONED", user.CreatedAt, null);
    }

    private static async Task<CardDto> CardAsync(HttpContext ctx, BlueOfficeDbContext db, SessionStore sessions, User? user, string sub, CancellationToken ct)
    {
        var caller = BlueAdminCaller.Of(ctx);
        var t = Texts(ctx);
        var (state, _, _) = State(ctx, user);
        var fields = new List<FieldDescriptor>();
        if (user is not null)
        {
            var now = DateTime.UtcNow;
            var files = db.Files.Where(f => f.OwnerId == user.Id && !f.IsDeleted);
            var documents = await files.CountAsync(ct);
            var bytes = await db.FileVersions.Where(v => files.Any(f => f.Id == v.FileId)).SumAsync(v => (long?)v.Size, ct) ?? 0;
            var links = await db.Shares.CountAsync(s => s.CreatedBy == user.Id && s.LinkToken != null && (s.ExpiresAt == null || s.ExpiresAt > now), ct);
            var principal = "user:" + user.Subject;
            var addins = await db.AddinInstalls.Where(i => i.UserKey == principal)
                .Join(db.Addins, i => i.AddinId, a => a.Id, (i, a) => new { a.Id, a.Name, i.Version }).OrderBy(a => a.Name).ToListAsync(ct);
            var ids = UserIds(user);
            var scripts = await db.ScriptSchedules.Where(s => ids.Contains(s.UserId)).OrderBy(s => s.Name)
                .Select(s => new { s.Id, s.Name, s.FileName, s.Enabled }).ToListAsync(ct);
            var open = OpenSessions(sessions, user).Count;
            fields.AddRange(
            [
                Field(t, "officeAccess", "bool", !user.AccessBlocked, caller.CanWrite && state is not "DELETED", "access", help: true),
                Field(t, "documents", "int", documents, false, "documents"),
                Field(t, "storageUsed", "bytes", bytes, false, "documents"),
                Field(t, "sharingLinks", "int", links, false, "documents"),
                Field(t, "openSessions", "int", open, false, "activity"),
                Field(t, "lastActivity", "datetime", user.LastSeenAt, false, "activity"),
                Field(t, "addins", "list", addins.Select(a => new { id = a.Id, label = a.Name, detail = a.Version }).ToList(), false, "activity"),
                Field(t, "scheduledScripts", "list", scripts.Select(s => new { id = s.Id, label = s.Name, detail = s.FileName }).ToList(), false, "activity"),
            ]);
        }

        var groups = new[] { "access", "documents", "activity" }.Select(k => new FieldGroup(k, "office.card.group." + k, t("office.card.group." + k))).ToList();
        var status = new { state, labelKey = "office.card.state." + state, label = t("office.card.state." + state) };
        var etag = BlueAdminContract.Etag($"card:{sub}:{user?.AccessBlocked}");
        return new CardDto(BlueAdminContract.Product, etag, "office.card.title", t("office.card.title"), status, groups, fields, []);
    }

    private static FieldDescriptor Field(Func<string, string> t, string key, string type, object? value, bool editable, string group, bool help = false) =>
        new(key, type, "office.card." + key, t("office.card." + key), value, editable,
            help ? $"office.card.{key}.help" : null, help ? t($"office.card.{key}.help") : null, Group: group);

    /// <summary>Ids a person may carry in sessions and schedules: the local id (BlueOffice storage) and the BlueID subject (hosts).</summary>
    internal static string[] UserIds(User user) => [user.Id.ToString(), user.Subject];

    /// <summary>Live editor sessions of a person.</summary>
    internal static List<EditorSession> OpenSessions(SessionStore sessions, User user)
    {
        var ids = UserIds(user);
        var now = DateTime.UtcNow;
        return [.. sessions.All.Where(s => s.ExpiresAt > now && ids.Contains(s.User.Id, StringComparer.Ordinal) && SameTenant(s, user))];
    }

    /// <summary>
    /// A session of the local store belongs to the tenant of its file's owner; host sessions carry the host's user id, which is the
    /// BlueID subject for BlueID-enabled hosts (unique in the tenant), so a subject match is taken as the same person.
    /// </summary>
    private static bool SameTenant(EditorSession s, User user) => s.Host.Protocol != HostProtocol.Local || s.User.Id == user.Id.ToString();

    /// <summary>Closes a person's live sessions and their collaboration connections.</summary>
    internal static int EndSessions(SessionStore sessions, RoomManager rooms, User user)
    {
        var open = OpenSessions(sessions, user);
        foreach (var s in open)
        {
            rooms.Find(s.RoomKey)?.Disconnect(s, (WebSocketCloseStatus)4003, "access revoked");
            sessions.Remove(s.Id);
        }

        return open.Count;
    }

    private static string? Name(HttpContext ctx) => ctx.User.FindFirst("name")?.Value;

    private static Func<string, string> Texts(HttpContext ctx)
    {
        var lang = BlueAdminText.Language(ctx);
        return key => BlueAdminText.Get(key, lang);
    }

    /// <summary>Section 6.2 body.</summary>
    public sealed record OffboardingRequest(List<StepRequest>? Steps, bool DryRun, string? RequestId);

    /// <summary>One selected step.</summary>
    public sealed record StepRequest(string Id, Dictionary<string, JsonElement>? Parameters);

    /// <summary>Result of a step (contract 6.2).</summary>
    public sealed record StepResult(string Id, string Status, string? MessageKey, string? Message);

    /// <summary>Section 5.1.</summary>
    public sealed record CardDto(string Product, string Etag, string TitleKey, string Title, object Status,
        IReadOnlyList<FieldGroup> Groups, IReadOnlyList<FieldDescriptor> Fields, IReadOnlyList<DeepLink> Links);

    /// <summary>Runs (or checks, with <c>dryRun</c>) the offboarding steps of one person.</summary>
    private sealed class Offboarding(
        BlueOfficeDbContext db, SessionStore sessions, RoomManager rooms, IMemoryCache cache, AuditService audit, IServiceProvider services,
        User user, bool known, BlueAdminCaller caller, string? callerName, DateTime now, bool dryRun, Func<string, string> t)
    {
        public async Task<StepResult> RunAsync(StepRequest step, CancellationToken ct)
        {
            try
            {
                var (status, key) = step.Id switch
                {
                    "transferDocuments" => await TransferAsync(step, ct),
                    "revokeSessions" => await RevokeSessionsAsync(ct),
                    "revokeSharingLinks" => await RevokeLinksAsync(ct),
                    "stopScheduledScripts" => await StopScriptsAsync(ct),
                    "removeAddins" => await RemoveAddinsAsync(ct),
                    _ => await BlockAsync(ct),
                };
                if (!dryRun && status == "SUCCEEDED")
                {
                    await audit.RecordAsync(AuditAction.Offboard, ResourceKind.User, user.Subject, caller.Sub ?? "", callerName, step.Id, null, ct);
                }

                return new StepResult(step.Id, status, key, key is null ? null : t(key));
            }
            catch (StepFailed e)
            {
                return new StepResult(step.Id, dryRun ? "WOULD_FAIL" : "FAILED", e.Key, t(e.Key));
            }
        }

        private string Done(bool nothingToDo) => dryRun ? "WOULD_SUCCEED" : nothingToDo ? "SKIPPED" : "SUCCEEDED";

        private async Task<(string, string?)> TransferAsync(StepRequest step, CancellationToken ct)
        {
            if (!known || !await db.Files.AnyAsync(f => f.OwnerId == user.Id, ct) && !await db.Folders.AnyAsync(f => f.OwnerId == user.Id, ct))
            {
                return (Done(true), "office.off.nothingToTransfer");
            }

            if (step.Parameters?.GetValueOrDefault("transferTo") is not { } to)
            {
                throw new StepFailed("office.off.err.transferToRequired");
            }

            var targetSub = to.ValueKind switch
            {
                JsonValueKind.String => to.GetString(),
                JsonValueKind.Object when to.TryGetProperty("id", out var id) && id.ValueKind == JsonValueKind.String => id.GetString(),
                _ => null,
            };
            var target = targetSub is null ? null : await db.Users.FirstOrDefaultAsync(u => u.Subject == targetSub, ct);
            if (target is null || target.DeletedAt is not null)
            {
                throw new StepFailed("office.off.err.targetUnknown");
            }

            if (target.Id == user.Id)
            {
                throw new StepFailed("office.off.err.targetSelf");
            }

            var files = await db.Files.Where(f => f.OwnerId == user.Id).ToListAsync(ct);
            var folders = await db.Folders.Where(f => f.OwnerId == user.Id).ToListAsync(ct);
            if (dryRun || (files.Count == 0 && folders.Count == 0))
            {
                return (Done(files.Count == 0 && folders.Count == 0), null);
            }

            // Everything moves under one new folder of the receiver, so their own tree stays as it was.
            var holder = new Folder
            {
                Name = $"{(user.DisplayName.Length > 0 ? user.DisplayName : user.Subject)} ({now:yyyy-MM-dd})",
                OwnerId = target.Id,
                CreatedAt = now,
                UpdatedAt = now,
            };
            db.Folders.Add(holder);
            var own = folders.Select(f => f.Id).ToHashSet();
            foreach (var f in folders)
            {
                f.OwnerId = target.Id;
                if (f.ParentId is not { } parent || !own.Contains(parent))
                {
                    f.ParentId = holder.Id;
                }
            }

            foreach (var f in files)
            {
                f.OwnerId = target.Id;
                if (f.FolderId is not { } folder || !own.Contains(folder))
                {
                    f.FolderId = holder.Id;
                }
            }

            // Grants to the receiver on these items are now ownership.
            var ids = files.Select(f => f.Id).Concat(folders.Select(f => f.Id)).ToList();
            await db.Shares.Where(s => s.GranteeUserId == target.Id && ids.Contains(s.ResourceId)).ExecuteDeleteAsync(ct);
            await db.SaveChangesAsync(ct);
            return ("SUCCEEDED", null);
        }

        private async Task<(string, string?)> RevokeSessionsAsync(CancellationToken ct)
        {
            if (dryRun || !known)
            {
                return (Done(!known), null);
            }

            EndSessions(sessions, rooms, user);

            // Every token issued until now is refused by BlueOffice (cookie sessions too).
            if (services.GetService<IBlueIdRevocations>() is { } revocations)
            {
                await revocations.RevokeUserAsync(user.TenantId, user.Subject, DateTimeOffset.UtcNow, "offboarding", ct);
            }

            return ("SUCCEEDED", null);
        }

        private async Task<(string, string?)> RevokeLinksAsync(CancellationToken ct)
        {
            var links = db.Shares.Where(s => s.CreatedBy == user.Id && s.LinkToken != null);
            var count = await links.CountAsync(ct);
            if (dryRun || count == 0)
            {
                return (Done(count == 0), null);
            }

            await links.ExecuteDeleteAsync(ct);
            return ("SUCCEEDED", null);
        }

        private async Task<(string, string?)> StopScriptsAsync(CancellationToken ct)
        {
            var ids = UserIds(user);
            var schedules = db.ScriptSchedules.Where(s => ids.Contains(s.UserId) && s.Enabled);
            var count = await schedules.CountAsync(ct);
            if (dryRun || count == 0)
            {
                return (Done(count == 0), null);
            }

            await schedules.ExecuteUpdateAsync(s => s
                .SetProperty(x => x.Enabled, false)
                .SetProperty(x => x.DisabledReason, "offboarding")
                .SetProperty(x => x.ProtectedToken, (string?)null), ct);
            return ("SUCCEEDED", null);
        }

        private async Task<(string, string?)> RemoveAddinsAsync(CancellationToken ct)
        {
            var principal = "user:" + user.Subject;
            var installs = db.AddinInstalls.Where(i => i.UserKey == principal);
            var count = await installs.CountAsync(ct);
            if (dryRun || count == 0)
            {
                return (Done(count == 0), null);
            }

            await installs.ExecuteDeleteAsync(ct);
            return ("SUCCEEDED", null);
        }

        private async Task<(string, string?)> BlockAsync(CancellationToken ct)
        {
            if (dryRun || user.AccessBlocked)
            {
                return (Done(user.AccessBlocked), null);
            }

            user.AccessBlocked = true;
            if (!known)
            {
                db.Users.Add(user);
            }

            await db.SaveChangesAsync(ct);
            UserAccess.Forget(cache, user.TenantId, user.Subject);
            EndSessions(sessions, rooms, user);
            return ("SUCCEEDED", null);
        }
    }

    private sealed class StepFailed(string key) : Exception(key)
    {
        public string Key { get; } = key;
    }
}

/// <summary>Whether an administrator blocked a person from BlueOffice (card <c>officeAccess</c>), cached 30 seconds per instance.</summary>
public static class UserAccess
{
    /// <summary>True when the person is blocked.</summary>
    public static async Task<bool> IsBlockedAsync(HttpContext ctx, string tenant, string sub)
    {
        var cache = ctx.RequestServices.GetRequiredService<IMemoryCache>();
        var key = Key(tenant, sub);
        if (cache.TryGetValue(key, out bool blocked))
        {
            return blocked;
        }

        var db = ctx.RequestServices.GetRequiredService<BlueOfficeDbContext>();
        blocked = await db.Users.IgnoreQueryFilters().AnyAsync(u => u.TenantId == tenant && u.Subject == sub && u.AccessBlocked, ctx.RequestAborted);
        cache.Set(key, blocked, TimeSpan.FromSeconds(30));
        return blocked;
    }

    /// <summary>Drops the cached answer after a change.</summary>
    public static void Forget(IMemoryCache cache, string tenant, string sub) => cache.Remove(Key(tenant, sub));

    private static string Key(string tenant, string sub) => $"user-access:{tenant}:{sub}";
}
