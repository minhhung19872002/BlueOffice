using System.Security.Claims;
using System.Security.Cryptography;
using BlueOffice.Api.Audit;
using BlueOffice.Api.Auth;
using BlueOffice.Api.Collab;
using BlueOffice.Api.Common;
using BlueOffice.Domain;
using BlueOffice.Infrastructure.Data;
using BlueOffice.Infrastructure.Hosts;
using Microsoft.Extensions.Options;

namespace BlueOffice.Api.Sessions;

/// <summary>File part of <see cref="SessionInfo"/>.</summary>
public sealed record SessionFile(string Id, string Name, long Size, string Version, string? OwnerId, string? ShareUrl, DateTime? LastModified);

/// <summary>Collaboration endpoint of a session.</summary>
public sealed record SessionCollab(string Url, string Protocol);

/// <summary>Session-scoped REST endpoints.</summary>
public sealed record SessionEndpointsDto(string Self, string Contents, string Checkpoint, string Refresh, string Audit, string Versions);

/// <summary>What the editor needs to start (response of <c>GET /edit</c> and <c>POST /api/sessions</c>).</summary>
public sealed record SessionInfo(
    string SessionId,
    string? SessionToken,
    DateTime ExpiresAt,
    string Host,
    string Protocol,
    SessionFile File,
    HostUser User,
    HostPermissions Permissions,
    string Mode,
    SessionCollab Collab,
    SessionEndpointsDto Endpoints,
    IReadOnlyList<string> AllowedOrigins,
    int AutosaveSeconds,
    DateTime? AccessTokenExpiresAt = null,
    HostPostMessage? PostMessage = null);

/// <summary>Outcome of <see cref="SessionService.SyncOfflineAsync"/>: "saved" or "conflict-copy" (then <see cref="ConflictCopy"/> is set).</summary>
public sealed record SyncResult(string Outcome, string? Version, HostCreatedFile? ConflictCopy);

/// <summary>POST /api/sessions body. Host session: Host+FileId+Token; WOPI: WopiSrc+Token; local: FileId only (with a user JWT).</summary>
public sealed record CreateSessionRequest(string? Host, string? FileId, string? Token, string? WopiSrc);

/// <summary>Creates, refreshes and revalidates editor sessions.</summary>
public sealed class SessionService(
    SessionStore store,
    HostRegistry hosts,
    HostTokenValidator validator,
    IBohpClient bohp,
    IWopiClient wopi,
    LocalHostStorage local,
    RoomManager rooms,
    AuditService audit,
    IHostNotifier notifier,
    UserService users,
    IOptions<CollabOptions> options,
    TimeProvider time,
    TenantContext tenants,
    IConfiguration configuration,
    ILogger<SessionService> logger)
{
    private DateTime Now => time.GetUtcNow().UtcDateTime;

    /// <summary>Session for a file of a configured host (BOHP token validated with the host JWKS; WOPI token checked by CheckFileInfo).</summary>
    public Task<SessionInfo> CreateHostSessionAsync(string hostName, string fileId, string? token, CancellationToken ct) =>
        CreateHostSessionAsync(hostName, fileId, token, null, null, ct);

    /// <summary>
    /// Session for a file of a configured host. <paramref name="action"/>: WOPI action (<c>view</c> forces read-only);
    /// <paramref name="tokenExpiresAt"/>: expiry of the host token (WOPI <c>access_token_ttl</c>).
    /// </summary>
    public async Task<SessionInfo> CreateHostSessionAsync(string hostName, string fileId, string? token, string? action, DateTime? tokenExpiresAt, CancellationToken ct)
    {
        var host = hosts.Find(hostName) ?? throw ApiException.NotFound("Host");
        if (string.IsNullOrEmpty(token))
        {
            throw new ApiException(StatusCodes.Status401Unauthorized, "Missing host access token.");
        }

        IHostStorage storage;
        var tenant = host.TenantId;
        switch (host.Protocol)
        {
            case HostProtocol.Bohp:
            case HostProtocol.Wopi when host.TenantFromToken:
                // BOHP tokens, and the WOPI tokens of a multi-tenant host (BlueDrive, BlueMail), are the agreed JWT:
                // JWKS of the host, aud, optional fid, tid (docs/bohp.md §A, docs/wopi-bluedrive.md §4).
                HostTokenClaims claims;
                try
                {
                    claims = await validator.ValidateAsync(host, token, ct);
                }
                catch (HostTokenException) when (host.Protocol == HostProtocol.Wopi)
                {
                    throw ApiException.Forbidden("The WOPI access token is not valid for this host.");
                }
                if (claims.FileId is { } fid && fid != fileId)
                {
                    throw ApiException.Forbidden("Token is not valid for this file.");
                }

                if (host.TenantFromToken)
                {
                    tenant = claims.Identity.FindFirst("tid")?.Value is { Length: > 0 and <= BlueOfficeDbContext.TenantIdMaxLength } tid
                        ? tid
                        : throw ApiException.Forbidden("The host token names no tenant.");
                }

                storage = host.Protocol == HostProtocol.Wopi ? wopi : bohp;
                break;
            case HostProtocol.Wopi:
                storage = wopi;
                break;
            default:
                throw ApiException.BadRequest("Unsupported host protocol.");
        }

        var info = await storage.GetFileAsync(new HostCallContext(host, token), fileId, ct);

        // WOPI "view", or a type PutFile cannot write back (docs/wopi-bluedrive.md §2): read-only for this session.
        var readOnly = host.Protocol == HostProtocol.Wopi && (string.Equals(action, "view", StringComparison.OrdinalIgnoreCase) || !WopiEditable(info.Name, OdfEditing(configuration)));
        return await StartAsync(host, storage, fileId, token, ReadOnlyIf(readOnly, info), tenant, tokenExpiresAt, readOnly, ct);
    }

    private static HostFileInfo ReadOnlyIf(bool readOnly, HostFileInfo info) =>
        readOnly ? info with { Permissions = info.Permissions with { Edit = false, Comment = false } } : info;

    /// <summary>
    /// <c>Wopi:OdfEditing</c> (default false): OpenDocument files of WOPI hosts may be edited. Off until the conversion
    /// back to .odt / .ods / .odp keeps everything (docs/PROGRESS.md, "Hạn chế đã biết").
    /// </summary>
    public static bool OdfEditing(IConfiguration configuration) => configuration.GetValue("Wopi:OdfEditing", false);

    /// <summary>
    /// True when a WOPI file of this name may be edited: OOXML types the editors save as such, and OpenDocument types
    /// when <paramref name="odf"/> (saves are converted back to the file's type, <see cref="OdfSaving"/>). PutFile cannot
    /// change a file's type: legacy binaries are view only (docs/wopi-bluedrive.md §2).
    /// </summary>
    public static bool WopiEditable(string fileName, bool odf) => Path.GetExtension(fileName).ToLowerInvariant() is
        ".docx" or ".docm" or ".dotx" or ".dotm" or ".xlsx" or ".xlsm" or ".xltx" or ".xltm"
        or ".pptx" or ".pptm" or ".potx" or ".potm" or ".ppsx" or ".ppsm"
        || (odf && Path.GetExtension(fileName).ToLowerInvariant() is (".odt" or ".ods" or ".odp"));

    /// <summary>
    /// WOPI <c>access_token_ttl</c>: milliseconds since 1970-01-01 UTC, an absolute time (Microsoft "host page", read
    /// 2026-12-07). <c>0</c>, empty or invalid: unknown.
    /// </summary>
    public static DateTime? TokenExpiry(string? ttl) =>
        long.TryParse(ttl, System.Globalization.NumberStyles.None, System.Globalization.CultureInfo.InvariantCulture, out var ms)
            && ms > 0 && ms < 253402300800000
            ? DateTimeOffset.FromUnixTimeMilliseconds(ms).UtcDateTime
            : null;

    /// <summary>Session from a WOPISrc URL (must belong to a configured WOPI host).</summary>
    public Task<SessionInfo> CreateWopiSessionAsync(string wopiSrc, string? token, CancellationToken ct) =>
        CreateWopiSessionAsync(wopiSrc, token, null, null, ct);

    /// <summary>Session from a WOPISrc URL with the WOPI action and the token expiry (<c>access_token_ttl</c>).</summary>
    public Task<SessionInfo> CreateWopiSessionAsync(string wopiSrc, string? token, string? action, DateTime? tokenExpiresAt, CancellationToken ct)
    {
        var match = hosts.FindWopi(wopiSrc) ?? throw ApiException.Forbidden("WOPISrc does not belong to a configured host.");
        return CreateHostSessionAsync(match.Host.Name, match.FileId, token, action, tokenExpiresAt, ct);
    }

    /// <summary>Session for a BlueOffice-managed file (user authenticated with OIDC).</summary>
    public async Task<SessionInfo> CreateLocalSessionAsync(ClaimsPrincipal principal, string fileId, CancellationToken ct)
    {
        var user = await users.CurrentAsync(principal, ct);
        var token = user.Id.ToString();
        var info = await local.GetFileAsync(new HostCallContext(LocalHostStorage.Host, token), fileId, ct);
        return await StartAsync(LocalHostStorage.Host, local, fileId, token, info, user.TenantId, null, false, ct);
    }

    /// <summary>Creates a session object for a WebSocket connection authenticated directly with a user JWT.</summary>
    public async Task<EditorSession> CreateLocalSessionObjectAsync(ClaimsPrincipal principal, string fileId, CancellationToken ct)
    {
        var info = await CreateLocalSessionAsync(principal, fileId, ct);
        return store.Get(info.SessionId, info.SessionToken, Now)!;
    }

    private async Task<SessionInfo> StartAsync(HostConfig host, IHostStorage storage, string fileId, string token, HostFileInfo info, string tenant, DateTime? tokenExpiresAt, bool readOnly, CancellationToken ct)
    {
        // A host session arrives without a BlueID token: its request runs in the session's tenant from here on (audit row).
        tenants.Use(tenant);
        if (!info.Permissions.View)
        {
            throw ApiException.Forbidden("No permission to open this file.");
        }

        var s = new EditorSession
        {
            // `{instance}~{guid}` when rooms are shared between instances (a proxy routes by the prefix).
            Id = rooms.Ownership is LocalRoomOwnership
                ? Guid.NewGuid().ToString("N")
                : $"{rooms.Ownership.InstanceId}{InstanceOptions.SessionSeparator}{Guid.NewGuid():N}",
            Token = Convert.ToBase64String(RandomNumberGenerator.GetBytes(32)).TrimEnd('=').Replace('+', '-').Replace('/', '_'),
            Host = host,
            Storage = storage,
            FileId = fileId,
            AccessToken = token,
            TenantId = tenant,
            File = info,
            CreatedAt = Now,
            ExpiresAt = Now + options.Value.SessionLifetime,
            AccessTokenExpiresAt = tokenExpiresAt,
            ReadOnly = readOnly,
        };
        store.Add(s);
        await audit.RecordAsync(AuditAction.Open, ResourceKind.File, fileId, info.User.Id, info.User.Name, $"mode={info.Permissions.Mode}", host, ct);
        return Info(s, includeToken: true);
    }

    /// <summary>Session info for the editor.</summary>
    public SessionInfo Info(EditorSession s, bool includeToken)
    {
        var mode = rooms.Find(s.RoomKey)?.ModeOf(s) ?? s.Permissions.Mode;
        var f = s.File;
        var basePath = $"/api/sessions/{s.Id}";
        return new SessionInfo(
            s.Id,
            includeToken ? s.Token : null,
            s.ExpiresAt,
            s.Host.Name,
            s.Host.Protocol.ToString().ToLowerInvariant(),
            new SessionFile(s.FileId, f.Name, f.Size, f.Version, f.OwnerId, f.ShareUrl, f.LastModified),
            f.User,
            f.Permissions with { Rename = mode == "edit" && (f.Permissions.Rename ?? f.Permissions.Edit) },
            mode,
            new SessionCollab($"/collab/{Uri.EscapeDataString(s.FileId)}?session={s.Id}", "y-protocols/v1+bo-json"),
            new SessionEndpointsDto(basePath, basePath + "/contents", basePath + "/checkpoint", basePath + "/refresh", basePath + "/audit", basePath + "/versions"),
            s.Host.AllowedOrigins,
            (int)options.Value.AutosaveInterval.TotalSeconds,
            s.AccessTokenExpiresAt,
            f.PostMessage);
    }

    /// <summary>
    /// Re-reads permissions from the host (optionally with a new access token). A change is pushed to the session's
    /// connections as <c>mode-changed</c>; losing all access closes them.
    /// </summary>
    public async Task<SessionInfo> RefreshAsync(EditorSession s, string? newToken, CancellationToken ct, DateTime? newTokenExpiresAt = null)
    {
        var previousToken = s.AccessToken;
        if (!string.IsNullOrEmpty(newToken) && s.Host.Protocol != HostProtocol.Local)
        {
            if (s.Host.Protocol == HostProtocol.Bohp || s.Host.TenantFromToken)
            {
                HostTokenClaims claims;
                try
                {
                    claims = await validator.ValidateAsync(s.Host, newToken, ct);
                }
                catch (HostTokenException) when (s.Host.Protocol == HostProtocol.Wopi)
                {
                    throw ApiException.Forbidden("The WOPI access token is not valid for this host.");
                }

                if (claims.Subject != s.User.Id)
                {
                    throw ApiException.Forbidden("Token belongs to another user.");
                }

                // A token of another tenant never continues a session (its rows and room belong to the first tenant).
                if (s.Host.TenantFromToken && claims.Identity.FindFirst("tid")?.Value != s.TenantId)
                {
                    throw ApiException.Forbidden("Token belongs to another tenant.");
                }
            }

            s.AccessToken = newToken;
            s.AccessTokenExpiresAt = newTokenExpiresAt;
            s.TokenRejected = false;
        }

        HostFileInfo info;
        try
        {
            info = await s.Storage.GetFileAsync(s.Context, s.FileId, ct);
            if (s.Host.Protocol == HostProtocol.Wopi && s.User.Id.Length > 0 && info.User.Id != s.User.Id)
            {
                // An opaque WOPI token of another user: CheckFileInfo names who it belongs to.
                s.AccessToken = previousToken;
                throw ApiException.Forbidden("Token belongs to another user.");
            }

            // A read-only WOPI session (view action, or a type PutFile cannot write) stays read-only.
            info = ReadOnlyIf(s.ReadOnly, info);
        }
        catch (HostException e) when (e.StatusCode is 401 && s.Host.Protocol == HostProtocol.Wopi)
        {
            // WOPI 401 = expired / invalid token, not a lost permission (docs/wopi-bluedrive.md §5): keep the session and
            // its mode until the host hands a new token.
            logger.LogInformation("WOPI token of {User} for {File} was rejected (401); waiting for a new token", s.User.Id, s.FileId);
            s.TokenRejected = true;
            info = s.File;
        }
        catch (HostException e) when (e.StatusCode is 401 or 403 or 404)
        {
            logger.LogInformation("Access to {File} revoked for {User} ({Status})", s.FileId, s.User.Id, e.StatusCode);
            info = s.File with { Permissions = HostPermissions.None };
        }

        var changed = info.Permissions != s.Permissions;
        s.File = info with { User = s.File.User.Id.Length > 0 && info.User.Id.Length == 0 ? s.File.User : info.User };
        s.ExpiresAt = Now + options.Value.SessionLifetime;
        if (changed)
        {
            await rooms.PermissionsChangedAsync(s);
            if (!info.Permissions.View)
            {
                store.Remove(s.Id);
            }
        }

        return Info(s, includeToken: false);
    }

    /// <summary>
    /// Uploads a document edited offline against <paramref name="baseVersion"/> (prompt §6A.3). If the host content did not
    /// change in the meantime (and no collaborative session holds unsaved changes) it becomes the new version; otherwise
    /// nothing is overwritten and a copy "&lt;name&gt; (xung đột - &lt;user&gt; - &lt;time&gt;).ext" is created next to the file.
    /// </summary>
    public async Task<SyncResult> SyncOfflineAsync(EditorSession s, byte[] content, string baseVersion, CancellationToken ct)
    {
        var room = rooms.Find(s.RoomKey);
        string? currentVersion = null;
        if (s.Permissions.Edit && room is not { Dirty: true })
        {
            try
            {
                var lockId = room is { LockHeld: true } ? room.LockId : null;
                var put = await s.Storage.PutContentsAsync(s.Context, s.FileId, content,
                    new HostPutOptions(baseVersion, lockId, "Offline edits by " + s.User.Name, [s.User.Id]), ct);
                s.File = s.File with { Version = put.Version };
                notifier.Publish(s.Host, HostEvents.FileSaved, s.FileId, new
                {
                    version = put.Version,
                    reason = "offline-sync",
                    editors = new[] { new { id = s.User.Id, name = s.User.Name } },
                });
                await audit.RecordAsync(AuditAction.Edit, ResourceKind.File, s.FileId, s.User.Id, s.User.Name, $"version {put.Version} (offline)", s.Host, ct);
                if (room is not null)
                {
                    // Participants reload from the new host content.
                    await room.ResetAsync(put.Version);
                }

                return new SyncResult("saved", put.Version, null);
            }
            catch (HostConflictException e)
            {
                currentVersion = e.CurrentVersion;
                logger.LogInformation("Offline sync of {File} by {User} conflicts ({Reason}); creating a copy", s.FileId, s.User.Id, e.Reason);
            }
        }

        var name = ConflictCopyName(s.File.Name, s.User.Name, time.GetUtcNow(), options.Value.TimeZone);

        // WOPI creates files relative to an existing file (PutRelativeFile); BOHP/local use the containing folder.
        var target = s.Host.Protocol == HostProtocol.Wopi ? s.FileId : s.File.FolderId ?? "";
        var copy = await s.Storage.CreateFileAsync(s.Context, target, name, content, ct);
        notifier.Publish(s.Host, HostEvents.ConflictCopyCreated, s.FileId, new
        {
            copy = new { id = copy.Id, name = copy.Name, version = copy.Version },
            baseVersion,
            currentVersion,
            user = new { id = s.User.Id, name = s.User.Name },
        });
        await audit.RecordAsync(AuditAction.Upload, ResourceKind.File, s.FileId, s.User.Id, s.User.Name, $"conflict copy {copy.Name}", s.Host, ct);
        return new SyncResult("conflict-copy", currentVersion ?? s.File.Version, copy);
    }

    /// <summary>"Báo cáo.docx" → "Báo cáo (xung đột - Trần Thị Bình - 2026-11-07 14-30).docx" (no ':' — invalid in file names).</summary>
    public static string ConflictCopyName(string fileName, string userName, DateTimeOffset at, string timeZone)
    {
        DateTimeOffset local;
        try
        {
            local = TimeZoneInfo.ConvertTime(at, TimeZoneInfo.FindSystemTimeZoneById(timeZone));
        }
        catch (Exception e) when (e is TimeZoneNotFoundException or InvalidTimeZoneException)
        {
            local = at.ToUniversalTime();
        }

        var ext = Path.GetExtension(fileName);
        var stem = Path.GetFileNameWithoutExtension(fileName);
        var user = new string(userName.Where(c => !char.IsControl(c) && c is not ('/' or '\\' or ':' or '*' or '?' or '"' or '<' or '>' or '|')).ToArray()).Trim();
        var stamp = local.ToString("yyyy-MM-dd HH-mm", System.Globalization.CultureInfo.InvariantCulture);
        var suffix = $" (xung đột - {(user.Length > 0 ? user : "?")} - {stamp})";
        var maxStem = Math.Max(1, 255 - suffix.Length - ext.Length);
        return (stem.Length > maxStem ? stem[..maxStem] : stem) + suffix + ext;
    }

    /// <summary>Revalidates every session of a host file (optionally only one user's) — host notification.</summary>
    public async Task<int> RevalidateAsync(string hostName, string fileId, string? userId, CancellationToken ct)
    {
        var matches = store.All.Where(s => s.Host.Name.Equals(hostName, StringComparison.OrdinalIgnoreCase)
            && s.FileId == fileId && (userId is null || s.User.Id == userId)).ToList();
        foreach (var s in matches)
        {
            await RefreshAsync(s, null, ct);
        }

        return matches.Count;
    }
}
