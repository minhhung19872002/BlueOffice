namespace BlueOffice.Infrastructure.Data;

/// <summary>
/// A BlueID security event handled by some api instance (its <c>jti</c>), kept 7 days to drop duplicates
/// (BlueID contract docs/05 §7.1; package interface <c>IBlueIdEventStore</c>). Shared by every instance.
/// </summary>
public sealed class BlueIdEventJti
{
    /// <summary>The event's <c>jti</c>.</summary>
    public string Jti { get; set; } = "";

    /// <summary>When it was handled (Unix seconds).</summary>
    public long SeenAt { get; set; }
}

/// <summary>The highest <c>bid_seq</c> handled per event subject (<c>type:id</c>): older events are dropped.</summary>
public sealed class BlueIdEventSeq
{
    /// <summary><c>subjectType:subjectId</c>.</summary>
    public string Subject { get; set; } = "";

    /// <summary>Highest sequence handled.</summary>
    public long Seq { get; set; }
}

/// <summary>
/// "This user / session / tenant was revoked at …" (BlueID contract docs/05 §7.5; package interface
/// <c>IBlueIdRevocations</c>), shared by every instance: a pushed event reaches one of them only.
/// </summary>
public sealed class BlueIdRevocation
{
    /// <summary><c>user:&lt;sub&gt;</c>, <c>session:&lt;sid&gt;</c> or <c>tenant:&lt;tid&gt;</c>.</summary>
    public string Key { get; set; } = "";

    /// <summary><c>user_disabled</c>, <c>sessions_revoked</c>, <c>tenant_suspended</c>…</summary>
    public string Reason { get; set; } = "";

    /// <summary>The event's time (Unix seconds): user revocations refuse tokens issued at or before it.</summary>
    public long Toe { get; set; }

    /// <summary>When the row may be forgotten (Unix seconds); null for tenants (kept until resumed).</summary>
    public long? ExpiresAt { get; set; }
}
