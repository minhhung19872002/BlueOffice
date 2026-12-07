namespace BlueOffice.Domain;

/// <summary>
/// A row that belongs to one BlueID tenant (contract docs/05 §5.3 claim <c>tid</c>). The tenant id is an opaque string
/// compared ordinally (§1 rule 4); <c>""</c> is the single tenant of an install without BlueID (dev, tests, legacy rows).
/// The context filters every such entity by the current tenant and stamps new rows (<c>BlueOfficeDbContext</c>).
/// </summary>
public interface ITenantOwned
{
    /// <summary>BlueID tenant id (<c>tid</c>), or <c>""</c> without BlueID.</summary>
    string TenantId { get; set; }
}

/// <summary>The tenant the current unit of work runs in.</summary>
public interface ITenantContext
{
    /// <summary>Current tenant (<c>""</c> without BlueID).</summary>
    string TenantId { get; }

    /// <summary>
    /// True for work that is not bound to one tenant (anonymous requests that resolve their tenant from the row they reach,
    /// background workers, BlueID events): no filter, and new rows must carry their tenant explicitly.
    /// </summary>
    bool AllTenants { get; }
}

/// <summary>Mutable <see cref="ITenantContext"/> registered per scope; starts unbound (<see cref="AllTenants"/>).</summary>
public sealed class TenantContext : ITenantContext
{
    /// <inheritdoc />
    public string TenantId { get; private set; } = "";

    /// <inheritdoc />
    public bool AllTenants { get; private set; } = true;

    /// <summary>Binds this scope to <paramref name="tenantId"/>; a scope is bound once (a second, different tenant throws).</summary>
    public void Use(string tenantId)
    {
        ArgumentNullException.ThrowIfNull(tenantId);
        if (!AllTenants && !string.Equals(TenantId, tenantId, StringComparison.Ordinal))
        {
            throw new InvalidOperationException("This scope is already bound to another tenant.");
        }

        TenantId = tenantId;
        AllTenants = false;
    }
}
