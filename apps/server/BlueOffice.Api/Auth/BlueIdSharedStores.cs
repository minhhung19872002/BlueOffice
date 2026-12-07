using System.Security.Claims;
using BlueID.AspNetCore;
using BlueOffice.Infrastructure.Data;
using Microsoft.EntityFrameworkCore;
using Microsoft.Extensions.DependencyInjection.Extensions;
using Microsoft.Extensions.Options;
using StackExchange.Redis;

namespace BlueOffice.Api.Auth;

/// <summary>
/// Where the BlueID package keeps handled events and revocations (<c>BlueId:SharedStore</c>). A pushed event or a back-channel
/// logout reaches one api instance only; with several instances every one of them must refuse the same tokens and skip what
/// another already handled (BlueID docs/11 "Tham chiếu gói", <c>IBlueIdRevocations</c> "Nhiều máy chủ": shared store required).
/// </summary>
public static class BlueIdSharedStores
{
    /// <summary>Memory of this process (one instance; the package default).</summary>
    public const string Memory = "Memory";

    /// <summary>Tables of the BlueOffice database (PostgreSQL for several instances).</summary>
    public const string Database = "Database";

    /// <summary>Redis / Valkey (<c>ConnectionStrings:Redis</c>, the same one as the room leases); it must persist (AOF/RDB).</summary>
    public const string Redis = "Redis";

    /// <summary>Registers the chosen stores; call before <c>AddBlueId</c>, which keeps stores already registered.</summary>
    public static void AddBlueIdSharedStores(this IServiceCollection services, string? store, string? redisConnection)
    {
        if (string.IsNullOrWhiteSpace(store) || store.Equals(Memory, StringComparison.OrdinalIgnoreCase))
        {
            return;
        }

        if (store.Equals(Database, StringComparison.OrdinalIgnoreCase))
        {
            services.AddSingleton<IBlueIdEventStore, DatabaseBlueIdEventStore>();
            services.AddSingleton<IBlueIdRevocations, DatabaseBlueIdRevocations>();
            return;
        }

        if (store.Equals(Redis, StringComparison.OrdinalIgnoreCase))
        {
            var cs = redisConnection ?? "localhost:6379";
            services.TryAddSingleton<IConnectionMultiplexer>(_ => ConnectionMultiplexer.Connect(cs));
            services.AddSingleton<IBlueIdEventStore>(sp => new RedisBlueIdEventStore(sp.GetRequiredService<IConnectionMultiplexer>()));
            services.AddSingleton<IBlueIdRevocations>(sp =>
                new RedisBlueIdRevocations(sp.GetRequiredService<IConnectionMultiplexer>(), sp.GetRequiredService<IOptions<BlueIdOptions>>()));
            return;
        }

        throw new InvalidOperationException($"BlueId:SharedStore '{store}' is not one of Memory, Database, Redis.");
    }

    internal static string UserKey(string sub) => "user:" + sub;

    internal static string SessionKey(string sid) => "session:" + sid;

    internal static string TenantKey(string tid) => "tenant:" + tid;

    /// <summary>
    /// The revocation that applies to <paramref name="token"/> among those found (tenant, then session, then user with
    /// <c>iat</c> at or before its time) — the rules of the package's in-memory store.
    /// </summary>
    internal static Revocation? Applying(ClaimsPrincipal token, Func<string, Revocation?> find)
    {
        if (token.FindFirst("tid")?.Value is { } tid && find(TenantKey(tid)) is { } t)
        {
            return t;
        }

        if (token.FindFirst("sid")?.Value is { } sid && find(SessionKey(sid)) is { } s)
        {
            return s;
        }

        return token.FindFirst("sub")?.Value is { } sub && find(UserKey(sub)) is { } u
               && long.TryParse(token.FindFirst("iat")?.Value, out var iat) && DateTimeOffset.FromUnixTimeSeconds(iat) <= u.Toe
            ? u
            : null;
    }
}

/// <summary>Handled BlueID events in the BlueOffice database (<see cref="BlueIdEventJti"/>, <see cref="BlueIdEventSeq"/>).</summary>
public sealed class DatabaseBlueIdEventStore(IServiceScopeFactory scopes, TimeProvider clock) : IBlueIdEventStore
{
    private static readonly TimeSpan Keep = TimeSpan.FromDays(7);

    /// <inheritdoc />
    public async Task<bool> SeenAsync(string jti, CancellationToken ct)
    {
        await using var scope = scopes.CreateAsyncScope();
        var db = scope.ServiceProvider.GetRequiredService<BlueOfficeDbContext>();
        return await db.BlueIdEventJtis.AsNoTracking().AnyAsync(e => e.Jti == jti, ct);
    }

    /// <inheritdoc />
    public async Task<long> LastSeqAsync(string subjectType, string subjectId, CancellationToken ct)
    {
        await using var scope = scopes.CreateAsyncScope();
        var db = scope.ServiceProvider.GetRequiredService<BlueOfficeDbContext>();
        var key = subjectType + ":" + subjectId;
        return await db.BlueIdEventSeqs.AsNoTracking().Where(e => e.Subject == key).Select(e => (long?)e.Seq).SingleOrDefaultAsync(ct) ?? 0;
    }

    /// <inheritdoc />
    public async Task MarkAsync(string jti, string subjectType, string subjectId, long seq, CancellationToken ct)
    {
        await using var scope = scopes.CreateAsyncScope();
        var db = scope.ServiceProvider.GetRequiredService<BlueOfficeDbContext>();
        var now = clock.GetUtcNow().ToUnixTimeSeconds();
        var subject = subjectType + ":" + subjectId;
        // Upserts in one statement each (SQLite ≥ 3.24 and PostgreSQL): the sequence is raised, never lowered.
        await db.Database.ExecuteSqlInterpolatedAsync(
            $"""INSERT INTO "BlueIdEventJtis" ("Jti", "SeenAt") VALUES ({jti}, {now}) ON CONFLICT ("Jti") DO UPDATE SET "SeenAt" = excluded."SeenAt" """, ct);
        await db.Database.ExecuteSqlInterpolatedAsync(
            $"""INSERT INTO "BlueIdEventSeqs" ("Subject", "Seq") VALUES ({subject}, {seq}) ON CONFLICT ("Subject") DO UPDATE SET "Seq" = excluded."Seq" WHERE excluded."Seq" > "BlueIdEventSeqs"."Seq" """, ct);
        var before = now - (long)Keep.TotalSeconds;
        await db.BlueIdEventJtis.Where(e => e.SeenAt < before).ExecuteDeleteAsync(ct);
    }
}

/// <summary>BlueID revocations in the BlueOffice database (<see cref="BlueIdRevocation"/>), read on every request with a token.</summary>
public sealed class DatabaseBlueIdRevocations(IServiceScopeFactory scopes, IOptions<BlueIdOptions> options, TimeProvider clock) : IBlueIdRevocations
{
    private long Expiry() => (clock.GetUtcNow() + options.Value.RevocationRetention).ToUnixTimeSeconds();

    /// <inheritdoc />
    public async Task RevokeUserAsync(string tid, string sub, DateTimeOffset toe, string reason, CancellationToken ct)
    {
        await using var scope = scopes.CreateAsyncScope();
        var db = scope.ServiceProvider.GetRequiredService<BlueOfficeDbContext>();
        var key = BlueIdSharedStores.UserKey(sub);
        var at = toe.ToUnixTimeSeconds();
        var expires = Expiry();
        // Never weakened: an older event does not replace a newer revocation.
        await db.Database.ExecuteSqlInterpolatedAsync(
            $"""INSERT INTO "BlueIdRevocations" ("Key", "Reason", "Toe", "ExpiresAt") VALUES ({key}, {reason}, {at}, {expires}) ON CONFLICT ("Key") DO UPDATE SET "Reason" = excluded."Reason", "Toe" = excluded."Toe", "ExpiresAt" = excluded."ExpiresAt" WHERE excluded."Toe" >= "BlueIdRevocations"."Toe" """, ct);
        await TrimAsync(db, ct);
    }

    /// <inheritdoc />
    public async Task RevokeSessionsAsync(IEnumerable<string> sids, DateTimeOffset toe, string reason, CancellationToken ct)
    {
        await using var scope = scopes.CreateAsyncScope();
        var db = scope.ServiceProvider.GetRequiredService<BlueOfficeDbContext>();
        var at = toe.ToUnixTimeSeconds();
        var expires = Expiry();
        foreach (var sid in sids)
        {
            var key = BlueIdSharedStores.SessionKey(sid);
            await db.Database.ExecuteSqlInterpolatedAsync(
                $"""INSERT INTO "BlueIdRevocations" ("Key", "Reason", "Toe", "ExpiresAt") VALUES ({key}, {reason}, {at}, {expires}) ON CONFLICT ("Key") DO UPDATE SET "Reason" = excluded."Reason", "Toe" = excluded."Toe", "ExpiresAt" = excluded."ExpiresAt" """, ct);
        }

        await TrimAsync(db, ct);
    }

    /// <inheritdoc />
    public async Task SuspendTenantAsync(string tid, DateTimeOffset toe, CancellationToken ct)
    {
        await using var scope = scopes.CreateAsyncScope();
        var db = scope.ServiceProvider.GetRequiredService<BlueOfficeDbContext>();
        var key = BlueIdSharedStores.TenantKey(tid);
        var at = toe.ToUnixTimeSeconds();
        // Kept until tenant.resumed (tenant.deleted: for good).
        await db.Database.ExecuteSqlInterpolatedAsync(
            $"""INSERT INTO "BlueIdRevocations" ("Key", "Reason", "Toe", "ExpiresAt") VALUES ({key}, {"tenant_suspended"}, {at}, NULL) ON CONFLICT ("Key") DO UPDATE SET "Reason" = excluded."Reason", "Toe" = excluded."Toe", "ExpiresAt" = NULL """, ct);
    }

    /// <inheritdoc />
    public async Task ResumeTenantAsync(string tid, CancellationToken ct)
    {
        await using var scope = scopes.CreateAsyncScope();
        var db = scope.ServiceProvider.GetRequiredService<BlueOfficeDbContext>();
        var key = BlueIdSharedStores.TenantKey(tid);
        await db.BlueIdRevocations.Where(r => r.Key == key).ExecuteDeleteAsync(ct);
    }

    /// <inheritdoc />
    public async Task<Revocation?> CheckAsync(ClaimsPrincipal token, CancellationToken ct)
    {
        var keys = new List<string>(3);
        if (token.FindFirst("tid")?.Value is { } tid)
        {
            keys.Add(BlueIdSharedStores.TenantKey(tid));
        }

        if (token.FindFirst("sid")?.Value is { } sid)
        {
            keys.Add(BlueIdSharedStores.SessionKey(sid));
        }

        if (token.FindFirst("sub")?.Value is { } sub)
        {
            keys.Add(BlueIdSharedStores.UserKey(sub));
        }

        if (keys.Count == 0)
        {
            return null;
        }

        await using var scope = scopes.CreateAsyncScope();
        var db = scope.ServiceProvider.GetRequiredService<BlueOfficeDbContext>();
        var now = clock.GetUtcNow().ToUnixTimeSeconds();
        var found = await db.BlueIdRevocations.AsNoTracking()
            .Where(r => keys.Contains(r.Key) && (r.ExpiresAt == null || r.ExpiresAt > now))
            .ToDictionaryAsync(r => r.Key, r => new Revocation(r.Reason, DateTimeOffset.FromUnixTimeSeconds(r.Toe)), StringComparer.Ordinal, ct);
        return BlueIdSharedStores.Applying(token, k => found.GetValueOrDefault(k));
    }

    private async Task TrimAsync(BlueOfficeDbContext db, CancellationToken ct)
    {
        var now = clock.GetUtcNow().ToUnixTimeSeconds();
        await db.BlueIdRevocations.Where(r => r.ExpiresAt != null && r.ExpiresAt <= now).ExecuteDeleteAsync(ct);
    }
}

/// <summary>Handled BlueID events in Redis / Valkey (after BlueID's <c>samples/SharedStores/ValkeyBlueIdStores.cs</c>).</summary>
public sealed class RedisBlueIdEventStore(IConnectionMultiplexer redis, string prefix = "blueoffice:blueid:") : IBlueIdEventStore
{
    // Raise the subject's seq, never lower it (one atomic step).
    private const string RaiseSeq = """
        local current = tonumber(redis.call('GET', KEYS[1]) or '0')
        if tonumber(ARGV[1]) > current then redis.call('SET', KEYS[1], ARGV[1]) end
        return 1
        """;

    /// <inheritdoc />
    public async Task<bool> SeenAsync(string jti, CancellationToken ct) => await redis.GetDatabase().KeyExistsAsync(prefix + "jti:" + jti);

    /// <inheritdoc />
    public async Task<long> LastSeqAsync(string subjectType, string subjectId, CancellationToken ct) =>
        (long?)await redis.GetDatabase().StringGetAsync(prefix + "seq:" + subjectType + ":" + subjectId) ?? 0;

    /// <inheritdoc />
    public async Task MarkAsync(string jti, string subjectType, string subjectId, long seq, CancellationToken ct)
    {
        var db = redis.GetDatabase();
        await db.StringSetAsync(prefix + "jti:" + jti, 1, TimeSpan.FromDays(7));
        await db.ScriptEvaluateAsync(RaiseSeq, [prefix + "seq:" + subjectType + ":" + subjectId], [seq]);
    }
}

/// <summary>BlueID revocations in Redis / Valkey, with the rules of the package's in-memory store.</summary>
public sealed class RedisBlueIdRevocations(IConnectionMultiplexer redis, IOptions<BlueIdOptions> options, string prefix = "blueoffice:blueid:") : IBlueIdRevocations
{
    // A user revocation is never weakened: keep the later toe (ARGV[2], Unix seconds).
    private const string RevokeLater = """
        local old = redis.call('HGET', KEYS[1], 'toe')
        if old and tonumber(old) > tonumber(ARGV[2]) then return 0 end
        redis.call('HSET', KEYS[1], 'reason', ARGV[1], 'toe', ARGV[2])
        redis.call('EXPIRE', KEYS[1], ARGV[3])
        return 1
        """;

    private long Retention => (long)options.Value.RevocationRetention.TotalSeconds;

    /// <inheritdoc />
    public async Task RevokeUserAsync(string tid, string sub, DateTimeOffset toe, string reason, CancellationToken ct) =>
        await redis.GetDatabase().ScriptEvaluateAsync(RevokeLater, [prefix + BlueIdSharedStores.UserKey(sub)], [reason, toe.ToUnixTimeSeconds(), Retention]);

    /// <inheritdoc />
    public async Task RevokeSessionsAsync(IEnumerable<string> sids, DateTimeOffset toe, string reason, CancellationToken ct)
    {
        var db = redis.GetDatabase();
        foreach (var sid in sids)
        {
            var key = prefix + BlueIdSharedStores.SessionKey(sid);
            await db.HashSetAsync(key, [new("reason", reason), new("toe", toe.ToUnixTimeSeconds())]);
            await db.KeyExpireAsync(key, options.Value.RevocationRetention);
        }
    }

    /// <inheritdoc />
    public async Task SuspendTenantAsync(string tid, DateTimeOffset toe, CancellationToken ct)
    {
        // Never expires by itself: only tenant.resumed lifts it.
        var key = prefix + BlueIdSharedStores.TenantKey(tid);
        var db = redis.GetDatabase();
        await db.HashSetAsync(key, [new("reason", "tenant_suspended"), new("toe", toe.ToUnixTimeSeconds())]);
        await db.KeyPersistAsync(key);
    }

    /// <inheritdoc />
    public async Task ResumeTenantAsync(string tid, CancellationToken ct) =>
        await redis.GetDatabase().KeyDeleteAsync(prefix + BlueIdSharedStores.TenantKey(tid));

    /// <inheritdoc />
    public async Task<Revocation?> CheckAsync(ClaimsPrincipal token, CancellationToken ct)
    {
        var db = redis.GetDatabase();
        var found = new Dictionary<string, Revocation>(StringComparer.Ordinal);
        foreach (var (claim, key) in new[] { ("tid", (Func<string, string>)BlueIdSharedStores.TenantKey), ("sid", BlueIdSharedStores.SessionKey), ("sub", BlueIdSharedStores.UserKey) })
        {
            if (token.FindFirst(claim)?.Value is not { } v)
            {
                continue;
            }

            var fields = await db.HashGetAsync(prefix + key(v), ["reason", "toe"]);
            if (!fields[0].IsNull && fields[1].TryParse(out long toe))
            {
                found[key(v)] = new Revocation(fields[0]!, DateTimeOffset.FromUnixTimeSeconds(toe));
            }
        }

        return BlueIdSharedStores.Applying(token, k => found.GetValueOrDefault(k));
    }
}
