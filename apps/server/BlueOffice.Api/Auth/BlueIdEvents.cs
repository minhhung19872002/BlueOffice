using BlueID.AspNetCore;
using BlueOffice.Domain;
using BlueOffice.Infrastructure.Data;
using Microsoft.EntityFrameworkCore;

namespace BlueOffice.Api.Auth;

/// <summary>
/// What BlueOffice does with BlueID's security events (contract §7). The package has already recorded revocations
/// (user disabled/deleted, sessions revoked, password changed, tenant suspended) before this runs, so tokens and cookie
/// sessions of those people are refused; here the data side follows. Handlers are idempotent (at-least-once delivery).
/// The scope is not bound to a tenant: every query names the event's tenant explicitly.
/// </summary>
public sealed class BlueOfficeEventHandler(BlueOfficeDbContext db, IObjectStore objects, ILogger<BlueOfficeEventHandler> log) : IBlueIdEventHandler
{
    /// <inheritdoc />
    public async Task HandleAsync(BlueIdEvent e, CancellationToken ct)
    {
        switch (e.Type)
        {
            case "tenant.deleted":
                // §7.2, §7.5: the tenant has ended; every row and object of it goes.
                await PurgeTenantAsync(e.TenantId, ct);
                break;
            case "user.deleted" when IsPermanent(e):
                // §7.5a: the person is gone for good; their personal data goes, documents others still use stay.
                await ForgetUserAsync(e.TenantId, e.SubjectId, ct);
                break;
            case "user.deleted":
                // Soft delete (restorable at BlueID): shown as deleted in BlueAdmin, documents kept for offboarding.
                await MarkAsync(e.TenantId, e.SubjectId, u => u.DeletedAt ??= e.Toe.UtcDateTime, ct);
                break;
            case "user.restored":
                await MarkAsync(e.TenantId, e.SubjectId, u => u.DeletedAt = null, ct);
                break;
            case "user.disabled":
                await MarkAsync(e.TenantId, e.SubjectId, u => u.Disabled = true, ct);
                break;
            case "user.enabled":
                await MarkAsync(e.TenantId, e.SubjectId, u => u.Disabled = false, ct);
                break;
            default:
                // Revocations are applied by the package; other events (user.updated, licence and role changes) are read
                // from the next token of that person.
                break;
        }
    }

    private async Task MarkAsync(string tid, string sub, Action<User> change, CancellationToken ct)
    {
        if (await db.Users.FirstOrDefaultAsync(u => u.TenantId == tid && u.Subject == sub, ct) is { } user)
        {
            change(user);
            await db.SaveChangesAsync(ct);
        }
    }

    private static bool IsPermanent(BlueIdEvent e) =>
        e.Payload.ValueKind == System.Text.Json.JsonValueKind.Object
        && e.Payload.TryGetProperty("permanent", out var p) && p.ValueKind == System.Text.Json.JsonValueKind.True;

    private async Task PurgeTenantAsync(string tid, CancellationToken ct)
    {
        var keys = await db.FileVersions.Where(v => v.TenantId == tid).Select(v => v.ObjectKey).ToListAsync(ct);
        foreach (var key in keys)
        {
            await objects.DeleteAsync(key, ct);
        }

        await db.Shares.Where(x => x.TenantId == tid).ExecuteDeleteAsync(ct);
        await db.FileVersions.Where(x => x.TenantId == tid).ExecuteDeleteAsync(ct);
        await db.Files.Where(x => x.TenantId == tid).ExecuteDeleteAsync(ct);
        await db.Folders.Where(x => x.TenantId == tid).ExecuteDeleteAsync(ct);
        await db.AuditEntries.Where(x => x.TenantId == tid).ExecuteDeleteAsync(ct);
        await db.CollabSessions.Where(x => x.TenantId == tid).ExecuteDeleteAsync(ct);
        await db.ScriptRuns.Where(x => x.TenantId == tid).ExecuteDeleteAsync(ct);
        await db.ScriptSchedules.Where(x => x.TenantId == tid).ExecuteDeleteAsync(ct);
        await db.AddinInstalls.Where(x => x.TenantId == tid).ExecuteDeleteAsync(ct);
        await db.Addins.Where(x => x.TenantId == tid).ExecuteDeleteAsync(ct);
        await db.Users.Where(x => x.TenantId == tid).ExecuteDeleteAsync(ct);
        log.LogInformation("Purged the data of deleted tenant {Tenant} ({Objects} objects)", tid, keys.Count);
    }

    private async Task ForgetUserAsync(string tid, string sub, CancellationToken ct)
    {
        var user = await db.Users.FirstOrDefaultAsync(u => u.TenantId == tid && u.Subject == sub, ct);
        var principal = $"user:{sub}";
        await db.AddinInstalls.Where(x => x.TenantId == tid && x.UserKey == principal).ExecuteDeleteAsync(ct);
        await db.ScriptSchedules.Where(x => x.TenantId == tid && x.UserId == sub).ExecuteDeleteAsync(ct);
        if (user is not null)
        {
            await db.Shares.Where(x => x.TenantId == tid && x.GranteeUserId == user.Id).ExecuteDeleteAsync(ct);

            // Their own documents are not anyone else's yet: kept (soft-deleted) for the tenant's administrators, who
            // move them with the offboarding of the admin contract before the deletion becomes permanent.
            await db.Files.Where(x => x.TenantId == tid && x.OwnerId == user.Id).ExecuteUpdateAsync(s => s.SetProperty(f => f.IsDeleted, true), ct);
            await db.Folders.Where(x => x.TenantId == tid && x.OwnerId == user.Id).ExecuteUpdateAsync(s => s.SetProperty(f => f.IsDeleted, true), ct);
            user.DisplayName = "";
            user.Email = null;
            user.DeletedAt ??= DateTime.UtcNow;
            await db.SaveChangesAsync(ct);
        }

        log.LogInformation("Forgot permanently deleted user {Subject} of tenant {Tenant}", sub, tid);
    }
}

/// <summary>Tenant status for BlueID's platform operators (contract §7.7).</summary>
public sealed class BlueOfficeTenantStatus(BlueOfficeDbContext db) : IBlueIdTenantStatusProvider
{
    /// <inheritdoc />
    public async Task<BlueIdTenantStatus> GetAsync(string tenantId, CancellationToken ct)
    {
        var users = await db.Users.LongCountAsync(u => u.TenantId == tenantId && u.DisplayName != "", ct);
        var bytes = await db.FileVersions.Where(v => v.TenantId == tenantId).SumAsync(v => (long?)v.Size, ct) ?? 0;
        return new BlueIdTenantStatus(users > 0, users, bytes);
    }
}
