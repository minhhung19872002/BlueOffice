namespace BlueOffice.Domain;

/// <summary>
/// The organization's BlueOffice settings (BlueAdmin contract 9): one row per tenant, values as JSON (keys of
/// <c>OrgPolicy</c>), a version for the ETag.
/// </summary>
public sealed class OrgSetting : ITenantOwned
{
    /// <summary>Tenant (BlueID <c>tid</c>); the key.</summary>
    public string TenantId { get; set; } = "";

    /// <summary>The values that differ from the defaults, as a JSON object.</summary>
    public string Values { get; set; } = "{}";

    /// <summary>Incremented on every write.</summary>
    public int Version { get; set; }

    /// <summary>Last write.</summary>
    public DateTime UpdatedAt { get; set; }

    /// <summary>BlueID subject of the last writer.</summary>
    public string? UpdatedBy { get; set; }
}

/// <summary>A long or idempotent administration operation (BlueAdmin contract 6.2 <c>requestId</c>, 8).</summary>
public sealed class AdminOperation : ITenantOwned
{
    /// <summary>Tenant.</summary>
    public string TenantId { get; set; } = "";

    /// <summary><c>op_…</c>.</summary>
    public string Id { get; set; } = "";

    /// <summary><c>offboarding</c>.</summary>
    public string Kind { get; set; } = "";

    /// <summary>The caller's <c>requestId</c> (idempotency for 24 hours).</summary>
    public string? RequestId { get; set; }

    /// <summary>BlueID subject the operation is about.</summary>
    public string Subject { get; set; } = "";

    /// <summary><c>RUNNING</c>, <c>SUCCEEDED</c>, <c>FAILED</c>, <c>PARTIAL</c>.</summary>
    public string Status { get; set; } = "RUNNING";

    /// <summary>0–100.</summary>
    public int Progress { get; set; }

    /// <summary>Step results as JSON.</summary>
    public string Results { get; set; } = "[]";

    /// <summary>Created.</summary>
    public DateTime CreatedAt { get; set; }

    /// <summary>Last change.</summary>
    public DateTime UpdatedAt { get; set; }
}
