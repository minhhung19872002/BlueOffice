using System.Linq.Expressions;
using BlueOffice.Domain;
using Microsoft.EntityFrameworkCore;
using Microsoft.EntityFrameworkCore.Storage.ValueConversion;

namespace BlueOffice.Infrastructure.Data;

/// <summary>
/// EF Core context (PostgreSQL in production, SQLite for dev/tests). Each provider has its own subclass
/// (<see cref="SqliteBlueOfficeDbContext"/>, <see cref="PostgresBlueOfficeDbContext"/>) so that each gets its own
/// migrations (<c>Data/Migrations/Sqlite</c>, <c>Data/Migrations/Postgres</c>); services resolve this base type.
/// Every <see cref="ITenantOwned"/> entity is filtered by the scope's <see cref="ITenantContext"/> (BlueID <c>tid</c>) and
/// new rows are stamped with it; an unbound scope (<see cref="ITenantContext.AllTenants"/>) sees every tenant.
/// </summary>
public abstract class BlueOfficeDbContext(DbContextOptions options, ITenantContext? tenant = null) : DbContext(options)
{
    private readonly ITenantContext _tenant = tenant ?? new TenantContext();

    /// <summary>Tenant of the scope (read by the query filters, evaluated per query).</summary>
    public string CurrentTenantId => _tenant.TenantId;

    /// <summary>True when the scope is not bound to a tenant (no filter).</summary>
    public bool AllTenants => _tenant.AllTenants;

    /// <summary>Users.</summary>
    public DbSet<User> Users => Set<User>();

    /// <summary>Folders.</summary>
    public DbSet<Folder> Folders => Set<Folder>();

    /// <summary>Files.</summary>
    public DbSet<FileItem> Files => Set<FileItem>();

    /// <summary>File versions.</summary>
    public DbSet<FileVersion> FileVersions => Set<FileVersion>();

    /// <summary>Shares and links.</summary>
    public DbSet<Share> Shares => Set<Share>();

    /// <summary>Audit log.</summary>
    public DbSet<AuditEntry> AuditEntries => Set<AuditEntry>();

    /// <summary>Product feedback (BlueAdmin contract 11.1).</summary>
    public DbSet<Feedback> Feedback => Set<Feedback>();

    /// <summary>Collaboration sessions.</summary>
    public DbSet<CollabSession> CollabSessions => Set<CollabSession>();

    /// <summary>Collaboration update log (snapshots + incremental batches), see <see cref="Storage.DatabaseObjectStore"/>.</summary>
    public DbSet<Storage.CollabLogEntry> CollabLog => Set<Storage.CollabLogEntry>();

    /// <summary>Scheduled BlueScript runs (CORE-SCRIPT-002).</summary>
    public DbSet<ScriptSchedule> ScriptSchedules => Set<ScriptSchedule>();

    /// <summary>Run history of scheduled scripts (CORE-SCRIPT-004).</summary>
    public DbSet<ScriptRun> ScriptRuns => Set<ScriptRun>();
    /// <summary>Organisation add-in catalogue (CORE-ADDIN-001).</summary>
    public DbSet<AddinEntry> Addins => Set<AddinEntry>();

    /// <summary>Per-user add-in installs (CORE-ADDIN-001).</summary>
    public DbSet<AddinInstall> AddinInstalls => Set<AddinInstall>();

    /// <summary>Organization settings (BlueAdmin contract 9).</summary>
    public DbSet<OrgSetting> OrgSettings => Set<OrgSetting>();

    /// <summary>Administration operations (BlueAdmin contract 6, 8).</summary>
    public DbSet<AdminOperation> AdminOperations => Set<AdminOperation>();

    /// <summary>BlueID events handled (deduplication, shared by every instance).</summary>
    public DbSet<BlueIdEventJti> BlueIdEventJtis => Set<BlueIdEventJti>();

    /// <summary>Highest BlueID event sequence handled per subject.</summary>
    public DbSet<BlueIdEventSeq> BlueIdEventSeqs => Set<BlueIdEventSeq>();

    /// <summary>BlueID revocations (users, sessions, tenants), shared by every instance.</summary>
    public DbSet<BlueIdRevocation> BlueIdRevocations => Set<BlueIdRevocation>();

    /// <inheritdoc />
    protected override void OnModelCreating(ModelBuilder modelBuilder)
    {
        modelBuilder.Entity<User>(e =>
        {
            e.HasIndex(x => new { x.TenantId, x.Subject }).IsUnique();
            e.Property(x => x.Subject).HasMaxLength(256);
            e.Property(x => x.DisplayName).HasMaxLength(256);
            e.Property(x => x.Email).HasMaxLength(320);
            e.Property(x => x.Licenses).HasMaxLength(1000);
        });
        modelBuilder.Entity<Folder>(e =>
        {
            e.HasIndex(x => new { x.OwnerId, x.ParentId });
            e.HasIndex(x => x.ParentId);
            e.Property(x => x.Name).HasMaxLength(255);
        });
        modelBuilder.Entity<FileItem>(e =>
        {
            e.HasIndex(x => x.FolderId);
            e.HasIndex(x => x.OwnerId);
            e.Property(x => x.Name).HasMaxLength(255);
            e.Property(x => x.ContentType).HasMaxLength(128);
        });
        modelBuilder.Entity<FileVersion>(e =>
        {
            e.HasIndex(x => new { x.FileId, x.Number }).IsUnique();
            e.Property(x => x.ObjectKey).HasMaxLength(512);
            e.Property(x => x.Sha256).HasMaxLength(64);
        });
        modelBuilder.Entity<Share>(e =>
        {
            e.HasIndex(x => new { x.ResourceKind, x.ResourceId });
            e.HasIndex(x => x.GranteeUserId);
            e.HasIndex(x => x.LinkToken).IsUnique();
            e.Property(x => x.ResourceKind).HasConversion<string>().HasMaxLength(16);
            e.Property(x => x.Role).HasConversion<string>().HasMaxLength(16);
            e.Property(x => x.LinkToken).HasMaxLength(64);
        });
        modelBuilder.Entity<AuditEntry>(e =>
        {
            e.HasIndex(x => new { x.Host, x.ResourceId, x.At });
            e.Property(x => x.Action).HasConversion<string>().HasMaxLength(16);
            e.Property(x => x.ResourceKind).HasConversion<string>().HasMaxLength(16);
            e.Property(x => x.Actor).HasMaxLength(256);
            e.Property(x => x.Host).HasMaxLength(64);
            e.Property(x => x.ResourceId).HasMaxLength(256);
        });
        modelBuilder.Entity<Feedback>(e =>
        {
            e.HasIndex(x => x.SubmittedAt);
            e.Property(x => x.Kind).HasConversion<string>().HasMaxLength(16);
            e.Property(x => x.Text).HasMaxLength(Domain.Feedback.MaxText);
            e.Property(x => x.Area).HasMaxLength(16);
            e.Property(x => x.Platform).HasMaxLength(16);
            e.Property(x => x.AppVersion).HasMaxLength(64);
        });
        modelBuilder.Entity<CollabSession>(e =>
        {
            e.HasIndex(x => x.RoomKey);
            e.Property(x => x.RoomKey).HasMaxLength(320);
            e.Property(x => x.FileId).HasMaxLength(256);
        });

        modelBuilder.Entity<ScriptSchedule>(e =>
        {
            e.HasIndex(x => new { x.Host, x.FileId, x.UserId });
            e.HasIndex(x => new { x.Enabled, x.NextRunAt });
            e.Property(x => x.Id).HasMaxLength(32);
            e.Property(x => x.Host).HasMaxLength(64);
            e.Property(x => x.FileId).HasMaxLength(256);
            e.Property(x => x.FileName).HasMaxLength(255);
            e.Property(x => x.UserId).HasMaxLength(256);
            e.Property(x => x.UserName).HasMaxLength(256);
            e.Property(x => x.Name).HasMaxLength(200);
            e.Property(x => x.Cron).HasMaxLength(120);
            e.Property(x => x.LastStatus).HasMaxLength(16);
            e.Property(x => x.LastError).HasMaxLength(2000);
            e.Property(x => x.DisabledReason).HasMaxLength(500);
            e.Property(x => x.ProtectedToken).HasMaxLength(16000);
        });
        modelBuilder.Entity<ScriptRun>(e =>
        {
            e.HasIndex(x => new { x.ScheduleId, x.StartedAt });
            e.Property(x => x.ScheduleId).HasMaxLength(32);
            e.Property(x => x.Status).HasMaxLength(16);
            e.Property(x => x.Error).HasMaxLength(2000);
            e.Property(x => x.Logs).HasMaxLength(8000);
            e.Property(x => x.Version).HasMaxLength(256);
        });

        modelBuilder.Entity<AddinEntry>(e =>
        {
            e.HasKey(x => new { x.TenantId, x.Id });
            e.Property(x => x.Id).HasMaxLength(128);
            e.Property(x => x.Version).HasMaxLength(64);
            e.Property(x => x.Name).HasMaxLength(100);
            e.Property(x => x.Apps).HasMaxLength(32);
            e.Property(x => x.PublishedBy).HasMaxLength(320);
        });

        modelBuilder.Entity<AddinInstall>(e =>
        {
            e.HasIndex(x => new { x.TenantId, x.AddinId, x.UserKey }).IsUnique();
            e.HasIndex(x => x.UserKey);
            e.Property(x => x.Id).HasMaxLength(32);
            e.Property(x => x.AddinId).HasMaxLength(128);
            e.Property(x => x.UserKey).HasMaxLength(600);
            e.Property(x => x.Permissions).HasMaxLength(4000);
            e.Property(x => x.Version).HasMaxLength(64);
        });

        modelBuilder.Entity<OrgSetting>(e =>
        {
            e.HasKey(x => x.TenantId);
            e.Property(x => x.Values).HasMaxLength(16000);
            e.Property(x => x.UpdatedBy).HasMaxLength(256);
        });
        modelBuilder.Entity<AdminOperation>(e =>
        {
            e.HasKey(x => new { x.TenantId, x.Id });
            e.HasIndex(x => new { x.TenantId, x.RequestId });
            e.Property(x => x.Id).HasMaxLength(40);
            e.Property(x => x.Kind).HasMaxLength(32);
            e.Property(x => x.RequestId).HasMaxLength(64);
            e.Property(x => x.Subject).HasMaxLength(256);
            e.Property(x => x.Status).HasMaxLength(16);
            e.Property(x => x.Results).HasMaxLength(64000);
        });

        // BlueID shared stores (BlueId:SharedStore=Database): not tenant-owned, read before a tenant is known.
        modelBuilder.Entity<BlueIdEventJti>(e =>
        {
            e.ToTable("BlueIdEventJtis");
            e.HasKey(x => x.Jti);
            e.Property(x => x.Jti).HasMaxLength(256);
            e.HasIndex(x => x.SeenAt);
        });
        modelBuilder.Entity<BlueIdEventSeq>(e =>
        {
            e.ToTable("BlueIdEventSeqs");
            e.HasKey(x => x.Subject);
            e.Property(x => x.Subject).HasMaxLength(600);
        });
        modelBuilder.Entity<BlueIdRevocation>(e =>
        {
            e.ToTable("BlueIdRevocations");
            e.HasKey(x => x.Key);
            e.Property(x => x.Key).HasMaxLength(600);
            e.Property(x => x.Reason).HasMaxLength(64);
            e.HasIndex(x => x.ExpiresAt);
        });

        modelBuilder.Entity<Storage.CollabLogEntry>(e =>
        {
            e.ToTable(SchemaUpgrades.CollabLogTable);
            e.HasKey(x => x.Key);
            e.Property(x => x.Key).HasMaxLength(512);
            e.Property(x => x.Room).HasMaxLength(512);
            e.Property(x => x.ContentType).HasMaxLength(128);
            e.HasIndex(x => x.Room).HasDatabaseName("IX_CollabLog_Room");
        });

        // Tenancy: one column, one filter per tenant-owned entity (BlueID contract docs/05 §5.2 step 5, §1 rule 4: opaque id).
        foreach (var t in modelBuilder.Model.GetEntityTypes().Where(t => typeof(ITenantOwned).IsAssignableFrom(t.ClrType)).ToList())
        {
            var b = modelBuilder.Entity(t.ClrType);
            b.Property(nameof(ITenantOwned.TenantId)).HasMaxLength(TenantIdMaxLength).IsRequired().HasDefaultValue("");
            if (t.FindIndex([t.FindProperty(nameof(ITenantOwned.TenantId))!]) is null && t.FindPrimaryKey()?.Properties[0].Name != nameof(ITenantOwned.TenantId))
            {
                b.HasIndex(nameof(ITenantOwned.TenantId));
            }

            b.HasQueryFilter(TenantFilter(t.ClrType));
        }

        // All timestamps are UTC; SQLite returns DateTimeKind.Unspecified, so restore the kind on read.
        var utc = new ValueConverter<DateTime, DateTime>(v => v, v => DateTime.SpecifyKind(v, DateTimeKind.Utc));
        var utcNullable = new ValueConverter<DateTime?, DateTime?>(v => v, v => v.HasValue ? DateTime.SpecifyKind(v.Value, DateTimeKind.Utc) : v);
        foreach (var p in modelBuilder.Model.GetEntityTypes().SelectMany(t => t.GetProperties()))
        {
            if (p.ClrType == typeof(DateTime))
            {
                p.SetValueConverter(utc);
            }
            else if (p.ClrType == typeof(DateTime?))
            {
                p.SetValueConverter(utcNullable);
            }
        }
    }

    /// <summary>Longest accepted tenant id (BlueID ids are UUID strings today, opaque by contract).</summary>
    public const int TenantIdMaxLength = 64;

    /// <inheritdoc />
    public override int SaveChanges(bool acceptAllChangesOnSuccess)
    {
        StampTenant();
        return base.SaveChanges(acceptAllChangesOnSuccess);
    }

    /// <inheritdoc />
    public override Task<int> SaveChangesAsync(bool acceptAllChangesOnSuccess, CancellationToken cancellationToken = default)
    {
        StampTenant();
        return base.SaveChangesAsync(acceptAllChangesOnSuccess, cancellationToken);
    }

    // e => AllTenants || e.TenantId == CurrentTenantId, with the context members read per query.
    private LambdaExpression TenantFilter(Type type)
    {
        var e = Expression.Parameter(type, "e");
        var self = Expression.Constant(this);
        return Expression.Lambda(
            Expression.OrElse(
                Expression.Property(self, nameof(AllTenants)),
                Expression.Equal(Expression.Property(e, nameof(ITenantOwned.TenantId)), Expression.Property(self, nameof(CurrentTenantId)))),
            e);
    }

    // New rows of a bound scope take its tenant; no row may move to, or be written into, another tenant.
    private void StampTenant()
    {
        foreach (var entry in ChangeTracker.Entries<ITenantOwned>())
        {
            if (entry.State == EntityState.Added && !AllTenants)
            {
                if (entry.Entity.TenantId.Length == 0)
                {
                    entry.Entity.TenantId = CurrentTenantId;
                }
                else if (!string.Equals(entry.Entity.TenantId, CurrentTenantId, StringComparison.Ordinal))
                {
                    throw new InvalidOperationException("A row cannot be added to another tenant.");
                }
            }
            else if (entry.State == EntityState.Modified && entry.Property(x => x.TenantId).IsModified
                && !string.Equals((string?)entry.Property(x => x.TenantId).OriginalValue, entry.Entity.TenantId, StringComparison.Ordinal))
            {
                throw new InvalidOperationException("A row cannot move to another tenant.");
            }
        }
    }
}
