namespace BlueOffice.Domain;

/// <summary>Sharing role. Ordered: a higher value includes every right of the lower ones.</summary>
public enum ShareRole
{
    /// <summary>No access.</summary>
    None = 0,

    /// <summary>Read and download.</summary>
    Viewer = 1,

    /// <summary>Viewer + comments.</summary>
    Commenter = 2,

    /// <summary>Commenter + edit content, rename, upload versions, restore.</summary>
    Editor = 3,

    /// <summary>Editor + delete, manage shares, read audit log.</summary>
    Owner = 4,
}

/// <summary>Kind of resource a share or audit entry points to.</summary>
public enum ResourceKind
{
    /// <summary>A file.</summary>
    File = 0,

    /// <summary>A folder (shares are inherited by everything inside).</summary>
    Folder = 1,

    /// <summary>A person (administration by BlueAdmin).</summary>
    User = 2,

    /// <summary>The organization (tenant) itself: its settings.</summary>
    Tenant = 3,
}

/// <summary>Audited actions (prompt §6A.6: who opened, edited, exported, printed, downloaded).</summary>
public enum AuditAction
{
    /// <summary>Document opened in the editor.</summary>
    Open,

    /// <summary>Document content changed (new version saved).</summary>
    Edit,

    /// <summary>Exported (PDF, other format).</summary>
    Export,

    /// <summary>Printed.</summary>
    Print,

    /// <summary>Raw content downloaded.</summary>
    Download,

    /// <summary>New file uploaded.</summary>
    Upload,

    /// <summary>Share or link created/removed.</summary>
    Share,

    /// <summary>Old version restored.</summary>
    Restore,

    /// <summary>File or folder renamed/moved.</summary>
    Rename,

    /// <summary>File or folder deleted.</summary>
    Delete,

    /// <summary>An organization setting changed (BlueAdmin contract 3.4).</summary>
    AdminSettings,

    /// <summary>A person's BlueOffice settings changed by an administrator (BlueAdmin contract 5.2).</summary>
    AdminUser,

    /// <summary>An offboarding step ran (BlueAdmin contract 6.2).</summary>
    Offboard,
}

/// <summary>A user known to BlueOffice (created on first authenticated request, keyed by the OIDC subject).</summary>
public sealed class User : ITenantOwned
{
    /// <summary>BlueID tenant (<see cref="ITenantOwned"/>).</summary>
    public string TenantId { get; set; } = "";

    /// <summary>Internal id.</summary>
    public Guid Id { get; set; } = Guid.NewGuid();

    /// <summary>OIDC <c>sub</c> claim (unique).</summary>
    public string Subject { get; set; } = "";

    /// <summary>Display name.</summary>
    public string DisplayName { get; set; } = "";

    /// <summary>E-mail (optional).</summary>
    public string? Email { get; set; }

    /// <summary>Creation time (UTC).</summary>
    public DateTime CreatedAt { get; set; }

    /// <summary>BlueID licences (<c>lic</c>) of the person's last token, space separated.</summary>
    public string? Licenses { get; set; }

    /// <summary>Last request of the person (written at most every few minutes).</summary>
    public DateTime? LastSeenAt { get; set; }

    /// <summary>Disabled at BlueID (event <c>user.disabled</c>, until <c>user.enabled</c>).</summary>
    public bool Disabled { get; set; }

    /// <summary>Deleted at BlueID (event <c>user.deleted</c>).</summary>
    public DateTime? DeletedAt { get; set; }

    /// <summary>An administrator of the organization blocked the person from BlueOffice (BlueAdmin card).</summary>
    public bool AccessBlocked { get; set; }
}

/// <summary>A folder. <see cref="ParentId"/> null = top level of the owner's drive.</summary>
public sealed class Folder : ITenantOwned
{
    /// <summary>BlueID tenant (<see cref="ITenantOwned"/>).</summary>
    public string TenantId { get; set; } = "";

    /// <summary>Id.</summary>
    public Guid Id { get; set; } = Guid.NewGuid();

    /// <summary>Name.</summary>
    public string Name { get; set; } = "";

    /// <summary>Parent folder.</summary>
    public Guid? ParentId { get; set; }

    /// <summary>Owner.</summary>
    public Guid OwnerId { get; set; }

    /// <summary>Creation time (UTC).</summary>
    public DateTime CreatedAt { get; set; }

    /// <summary>Last change (UTC).</summary>
    public DateTime UpdatedAt { get; set; }

    /// <summary>Soft-deleted.</summary>
    public bool IsDeleted { get; set; }
}

/// <summary>A file; content lives in <see cref="FileVersion"/> objects.</summary>
public sealed class FileItem : ITenantOwned
{
    /// <summary>BlueID tenant (<see cref="ITenantOwned"/>).</summary>
    public string TenantId { get; set; } = "";

    /// <summary>Id.</summary>
    public Guid Id { get; set; } = Guid.NewGuid();

    /// <summary>File name with extension.</summary>
    public string Name { get; set; } = "";

    /// <summary>Containing folder (null = top level).</summary>
    public Guid? FolderId { get; set; }

    /// <summary>Owner.</summary>
    public Guid OwnerId { get; set; }

    /// <summary>MIME type.</summary>
    public string ContentType { get; set; } = "application/octet-stream";

    /// <summary>Size of the current version.</summary>
    public long Size { get; set; }

    /// <summary>Current version number (1-based).</summary>
    public int CurrentVersion { get; set; }

    /// <summary>Creation time (UTC).</summary>
    public DateTime CreatedAt { get; set; }

    /// <summary>Last change (UTC).</summary>
    public DateTime UpdatedAt { get; set; }

    /// <summary>Soft-deleted.</summary>
    public bool IsDeleted { get; set; }
}

/// <summary>An immutable version of a file's content.</summary>
public sealed class FileVersion : ITenantOwned
{
    /// <summary>BlueID tenant (<see cref="ITenantOwned"/>).</summary>
    public string TenantId { get; set; } = "";

    /// <summary>Id.</summary>
    public Guid Id { get; set; } = Guid.NewGuid();

    /// <summary>File.</summary>
    public Guid FileId { get; set; }

    /// <summary>Version number (1-based, increasing).</summary>
    public int Number { get; set; }

    /// <summary>Object store key of the content.</summary>
    public string ObjectKey { get; set; } = "";

    /// <summary>Size in bytes.</summary>
    public long Size { get; set; }

    /// <summary>SHA-256 (hex) of the content.</summary>
    public string Sha256 { get; set; } = "";

    /// <summary>Author.</summary>
    public Guid CreatedBy { get; set; }

    /// <summary>Creation time (UTC).</summary>
    public DateTime CreatedAt { get; set; }

    /// <summary>Optional note (e.g. "Restored from v2", list of collaborative editors).</summary>
    public string? Note { get; set; }
}

/// <summary>A grant of a role on a file or folder, either to a user or as a (possibly expiring) link.</summary>
public sealed class Share : ITenantOwned
{
    /// <summary>BlueID tenant (<see cref="ITenantOwned"/>).</summary>
    public string TenantId { get; set; } = "";

    /// <summary>Id.</summary>
    public Guid Id { get; set; } = Guid.NewGuid();

    /// <summary>Kind of resource.</summary>
    public ResourceKind ResourceKind { get; set; }

    /// <summary>File or folder id.</summary>
    public Guid ResourceId { get; set; }

    /// <summary>Grantee (null for link shares).</summary>
    public Guid? GranteeUserId { get; set; }

    /// <summary>Granted role (never <see cref="ShareRole.Owner"/>).</summary>
    public ShareRole Role { get; set; }

    /// <summary>Secret link token (null for user shares).</summary>
    public string? LinkToken { get; set; }

    /// <summary>Expiry (UTC); null = no expiry.</summary>
    public DateTime? ExpiresAt { get; set; }

    /// <summary>Creator.</summary>
    public Guid CreatedBy { get; set; }

    /// <summary>Creation time (UTC).</summary>
    public DateTime CreatedAt { get; set; }
}

/// <summary>One audit log record.</summary>
public sealed class AuditEntry : ITenantOwned
{
    /// <summary>BlueID tenant (<see cref="ITenantOwned"/>).</summary>
    public string TenantId { get; set; } = "";

    /// <summary>Id.</summary>
    public long Id { get; set; }

    /// <summary>Time (UTC).</summary>
    public DateTime At { get; set; }

    /// <summary>Actor: internal user id, host user id or "link:&lt;share id&gt;".</summary>
    public string Actor { get; set; } = "";

    /// <summary>Actor display name.</summary>
    public string? ActorName { get; set; }

    /// <summary>Action.</summary>
    public AuditAction Action { get; set; }

    /// <summary>Host name ("local" for BlueOffice-managed files).</summary>
    public string Host { get; set; } = "local";

    /// <summary>Resource kind.</summary>
    public ResourceKind ResourceKind { get; set; }

    /// <summary>Resource id (string because host ids are opaque).</summary>
    public string ResourceId { get; set; } = "";

    /// <summary>Free-form detail (JSON or text).</summary>
    public string? Detail { get; set; }

    /// <summary>Client IP address.</summary>
    public string? IpAddress { get; set; }
}

/// <summary>Kind of a <see cref="Feedback"/> (BlueAdmin contract 11.1 <c>kind</c>).</summary>
public enum FeedbackKind
{
    /// <summary>Something the person liked.</summary>
    Praise,

    /// <summary>Something that went wrong.</summary>
    Problem,

    /// <summary>An idea.</summary>
    Suggestion,
}

/// <summary>Product feedback a person sent from an app (BlueAdmin contract 11.1, P-OFFICE-13). No attachments or logs.</summary>
public sealed class Feedback : ITenantOwned
{
    /// <summary>Longest accepted text.</summary>
    public const int MaxText = 4000;

    /// <summary>BlueID tenant (<see cref="ITenantOwned"/>).</summary>
    public string TenantId { get; set; } = "";

    /// <summary>Id.</summary>
    public long Id { get; set; }

    /// <summary>Time (UTC).</summary>
    public DateTime SubmittedAt { get; set; }

    /// <summary>Kind.</summary>
    public FeedbackKind Kind { get; set; }

    /// <summary>Rating 1–5, or none.</summary>
    public int? Rating { get; set; }

    /// <summary>Text (at most <see cref="MaxText"/> characters).</summary>
    public string Text { get; set; } = "";

    /// <summary>Product area: doc, sheet, slide or other.</summary>
    public string Area { get; set; } = "other";

    /// <summary>web or desktop.</summary>
    public string Platform { get; set; } = "web";

    /// <summary>App version, when the client sent one.</summary>
    public string? AppVersion { get; set; }

    /// <summary>The person allowed administrators to contact them.</summary>
    public bool ContactAllowed { get; set; }

    /// <summary>The sender, kept only when <see cref="ContactAllowed"/> is true.</summary>
    public Guid? UserId { get; set; }
}

/// <summary>A collaborative editing session of one document (one row per room lifetime).</summary>
public sealed class CollabSession : ITenantOwned
{
    /// <summary>BlueID tenant (<see cref="ITenantOwned"/>).</summary>
    public string TenantId { get; set; } = "";

    /// <summary>Id.</summary>
    public Guid Id { get; set; } = Guid.NewGuid();

    /// <summary>Room key ("local/&lt;file id&gt;" or "&lt;host&gt;/&lt;file id&gt;").</summary>
    public string RoomKey { get; set; } = "";

    /// <summary>Host name.</summary>
    public string Host { get; set; } = "local";

    /// <summary>File id in the host.</summary>
    public string FileId { get; set; } = "";

    /// <summary>Start (UTC).</summary>
    public DateTime StartedAt { get; set; }

    /// <summary>End (UTC); null while active.</summary>
    public DateTime? EndedAt { get; set; }

    /// <summary>Maximum number of simultaneous participants.</summary>
    public int PeakParticipants { get; set; }

    /// <summary>Number of document updates relayed.</summary>
    public long UpdateCount { get; set; }

    /// <summary>Last version written to the host.</summary>
    public string? LastSavedVersion { get; set; }

    /// <summary>Comma-separated ids of users who edited during the session.</summary>
    public string? Editors { get; set; }
}
