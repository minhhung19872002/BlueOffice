using System.Security.Claims;
using System.Security.Cryptography;
using System.Text;
using System.Text.Json;
using BlueOffice.Api.Auth;
using BlueOffice.Api.Common;

namespace BlueOffice.Api.BlueAdmin;

/// <summary>
/// The BlueAdmin product administration contract (BlueAdmin <c>docs/05-hop-dong-quan-tri.md</c>, version 1.0) as BlueOffice
/// serves it under <c>/blueadmin/v1</c>: envelope, contract header, stable error codes, who calls.
/// </summary>
public static class BlueAdminContract
{
    /// <summary>Contract version installed (header <c>BlueAdmin-Contract</c>, section 1).</summary>
    public const string Version = "1.0";

    /// <summary>Header carrying <see cref="Version"/> on every answer.</summary>
    public const string Header = "BlueAdmin-Contract";

    /// <summary>Path prefix.</summary>
    public const string Prefix = "/blueadmin/v1";

    /// <summary>Product key at BlueAdmin.</summary>
    public const string Product = "OFFICE";

    /// <summary>App role of the BlueAdmin application's own read-only token (section 2.2).</summary>
    public const string ReaderRole = "AdminCenter.Read";

    /// <summary>camelCase; null values are written (<c>nextCursor: null</c>, <c>value: null</c>).</summary>
    public static readonly JsonSerializerOptions Json = new(JsonSerializerDefaults.Web);

    /// <summary>Section 3.1 success envelope.</summary>
    public static IResult Ok(object? data, int status = StatusCodes.Status200OK) =>
        Results.Json(new Envelope(true, data, null, []), Json, statusCode: status);

    /// <summary>Section 3.1.</summary>
    public sealed record Envelope(bool Success, object? Data, string? Message, IReadOnlyList<ErrorItem> Errors);

    /// <summary>One error of <see cref="Envelope.Errors"/>.</summary>
    public sealed record ErrorItem(string Code, string? Field);

    /// <summary>A quoted ETag over a canonical string.</summary>
    public static string Etag(string canonical) =>
        "\"" + Convert.ToHexStringLower(SHA256.HashData(Encoding.UTF8.GetBytes(canonical)))[..20] + "\"";

    /// <summary>Section 3.4: <c>If-Match</c> must be present and equal to the current ETag.</summary>
    public static void CheckIfMatch(HttpRequest request, string current)
    {
        var ifMatch = request.Headers.IfMatch.ToString();
        if (ifMatch.Length == 0)
        {
            throw new BlueAdminException(412, "if_match_required", "error.if_match_required");
        }

        if (ifMatch != "*" && !ifMatch.Split(',').Select(x => x.Trim()).Contains(current, StringComparer.Ordinal))
        {
            throw new BlueAdminException(412, "etag_mismatch", "error.etag_mismatch");
        }
    }
}

/// <summary>An error answer (contract section 14): HTTP status, stable code, translated message, field errors.</summary>
public sealed class BlueAdminException(int status, string code, string textKey, IReadOnlyList<BlueAdminContract.ErrorItem>? fieldErrors = null) : Exception(code)
{
    /// <summary>HTTP status.</summary>
    public int Status { get; } = status;

    /// <summary>Stable code.</summary>
    public string Code { get; } = code;

    /// <summary>Key of the message in <see cref="BlueAdminText"/>.</summary>
    public string TextKey { get; } = textKey;

    /// <summary>Field errors of <c>validation_failed</c>.</summary>
    public IReadOnlyList<BlueAdminContract.ErrorItem> FieldErrors { get; } = fieldErrors ?? [];

    /// <summary>Extra headers (<c>WWW-Authenticate</c>).</summary>
    public List<(string Name, string Value)> Headers { get; } = [];

    /// <summary>The envelope of this error.</summary>
    public IResult ToResult(HttpContext ctx)
    {
        foreach (var (name, value) in Headers)
        {
            ctx.Response.Headers[name] = value;
        }

        var body = new BlueAdminContract.Envelope(false, null, BlueAdminText.Get(TextKey, BlueAdminText.Language(ctx)), [new(Code, null), .. FieldErrors]);
        return Results.Json(body, BlueAdminContract.Json, statusCode: Status);
    }

    /// <summary>401.</summary>
    public static BlueAdminException Unauthorized() =>
        new(401, "unauthorized", "error.unauthorized") { Headers = { ("WWW-Authenticate", "Bearer") } };

    /// <summary>403: missing <c>office.admin</c> / <c>AdminCenter.Read</c>.</summary>
    public static BlueAdminException InsufficientScope() =>
        new(403, "insufficient_scope", "error.insufficient_scope")
        {
            Headers = { ("WWW-Authenticate", $"Bearer error=\"insufficient_scope\", scope=\"{BlueIdSettings.OfficeAdmin}\"") },
        };

    /// <summary>403: the person does not administer BlueOffice.</summary>
    public static BlueAdminException Forbidden() => new(403, "forbidden", "error.forbidden");

    /// <summary>404 with a stable code.</summary>
    public static BlueAdminException NotFound(string code) => new(404, code, "error." + code);

    /// <summary>400 with a stable code.</summary>
    public static BlueAdminException BadRequest(string code) => new(400, code, "error." + code);

    /// <summary>400 <c>validation_failed</c> with field errors.</summary>
    public static BlueAdminException Validation(IEnumerable<(string Code, string Field)> errors) =>
        new(400, "validation_failed", "error.validation_failed", errors.Select(e => new BlueAdminContract.ErrorItem(e.Code, e.Field)).ToList());
}

/// <summary>Who calls (contract 2.2–2.3), set by <see cref="BlueAdminGate"/>.</summary>
public sealed record BlueAdminCaller(bool IsApp, string? Sub, string Tenant, bool SupportSession)
{
    private const string ItemKey = "bo-blueadmin-caller";

    /// <summary>The caller of this request.</summary>
    public static BlueAdminCaller Of(HttpContext ctx) =>
        ctx.Items[ItemKey] as BlueAdminCaller ?? throw BlueAdminException.Unauthorized();

    /// <summary>Writes are refused to the read-only application token and to support sessions.</summary>
    public bool CanWrite => !IsApp && !SupportSession;

    /// <summary>Throws unless <see cref="CanWrite"/>.</summary>
    public void DemandWrite()
    {
        if (IsApp)
        {
            throw BlueAdminException.InsufficientScope();
        }

        if (SupportSession)
        {
            throw new BlueAdminException(403, "support_session_read_only", "error.support_session_read_only");
        }
    }

    internal void Attach(HttpContext ctx) => ctx.Items[ItemKey] = this;
}

/// <summary>
/// Authenticates and authorizes <c>/blueadmin/v1</c> (contract 2.2–2.3) before the rest of BlueOffice sees the request:
/// a person's BlueID token with scope <c>office.admin</c> whose person holds <c>Office.Admin</c> (or is a global administrator
/// of the tenant), or the BlueAdmin application's token with <c>AdminCenter.Read</c> for <c>GET /health</c>, <c>/summary</c>,
/// <c>/reports…</c>. Every answer carries <c>BlueAdmin-Contract</c>. Elsewhere an <c>office.admin</c> token is refused
/// (<see cref="BlueIdSetup"/>).
/// </summary>
public static class BlueAdminGate
{
    private static readonly string[] AppPaths = ["/health", "/summary", "/reports"];

    /// <summary>Adds the gate for <c>/blueadmin/v1</c>; place it after authentication and before the tenancy middleware.</summary>
    public static IApplicationBuilder UseBlueAdminGate(this IApplicationBuilder app) => app.Use(async (ctx, next) =>
    {
        if (!ctx.Request.Path.StartsWithSegments(BlueAdminContract.Prefix))
        {
            await next();
            return;
        }

        ctx.Response.OnStarting(() =>
        {
            ctx.Response.Headers[BlueAdminContract.Header] = BlueAdminContract.Version;
            return Task.CompletedTask;
        });
        try
        {
            Authorize(ctx);
        }
        catch (BlueAdminException e)
        {
            await e.ToResult(ctx).ExecuteAsync(ctx);
            return;
        }

        await next();
    });

    private static void Authorize(HttpContext ctx)
    {
        var user = ctx.User;
        var bearer = ctx.Request.Headers.Authorization.ToString().StartsWith("Bearer ", StringComparison.OrdinalIgnoreCase);

        // BlueID access tokens only: the web app's cookie is not a way in (BlueAdmin never holds it).
        if (ctx.RequestServices.GetService<BlueIdSettings>() is null || !bearer || user.Identity?.IsAuthenticated != true
            || user.FindFirst(AuthSetup.HostClaim) is not null || user.FindFirst(AuthSetup.ApiKeyClaim) is not null)
        {
            throw BlueAdminException.Unauthorized();
        }

        if (user.FindFirstValue("tid") is not { Length: > 0 } tenant)
        {
            throw BlueAdminException.Unauthorized();
        }

        if (user.FindFirstValue("idtyp") == "app")
        {
            var rest = ctx.Request.Path.Value![BlueAdminContract.Prefix.Length..];
            if (!user.FindAll("roles").Any(c => c.Value == BlueAdminContract.ReaderRole)
                || !HttpMethods.IsGet(ctx.Request.Method)
                || !AppPaths.Any(p => rest == p || rest.StartsWith(p + "/", StringComparison.Ordinal)))
            {
                throw BlueAdminException.InsufficientScope();
            }

            new BlueAdminCaller(true, null, tenant, false).Attach(ctx);
            return;
        }

        if (!BlueIdSetup.Scopes(user).Contains(BlueIdSettings.OfficeAdmin))
        {
            throw BlueAdminException.InsufficientScope();
        }

        if (!BlueIdSetup.IsOfficeAdmin(user))
        {
            throw BlueAdminException.Forbidden();
        }

        new BlueAdminCaller(false, user.FindFirstValue("sub"), tenant, IsSupportSession(user)).Attach(ctx);
    }

    /// <summary>A support session of the platform operator: <c>act.bid_support = true</c> (BlueID contract 5.3).</summary>
    private static bool IsSupportSession(ClaimsPrincipal user)
    {
        if (user.FindFirstValue("act") is not { Length: > 0 } act)
        {
            return false;
        }

        try
        {
            using var doc = JsonDocument.Parse(act);
            return doc.RootElement.ValueKind == JsonValueKind.Object
                && doc.RootElement.TryGetProperty("bid_support", out var v) && v.ValueKind == JsonValueKind.True;
        }
        catch (JsonException)
        {
            return false;
        }
    }
}

/// <summary>Turns <see cref="BlueAdminException"/> and BlueOffice's own <see cref="ApiException"/> into the contract's envelope.</summary>
public sealed class BlueAdminErrorFilter : IEndpointFilter
{
    /// <inheritdoc />
    public async ValueTask<object?> InvokeAsync(EndpointFilterInvocationContext context, EndpointFilterDelegate next)
    {
        try
        {
            return await next(context);
        }
        catch (BlueAdminException e)
        {
            return e.ToResult(context.HttpContext);
        }
        catch (ApiException e) when (e.Status is 400 or 404 or 409)
        {
            var mapped = e.Status switch
            {
                404 => BlueAdminException.NotFound("not_found"),
                409 => new BlueAdminException(409, "conflict", "error.conflict"),
                _ => BlueAdminException.BadRequest("validation_failed"),
            };
            return mapped.ToResult(context.HttpContext);
        }
    }
}

/// <summary>A displayed field (contract 3.3).</summary>
public sealed record FieldDescriptor(
    string Key, string Type, string LabelKey, string Label, object? Value, bool Editable,
    string? DescriptionKey = null, string? Description = null, bool? Required = null, string? Group = null,
    FieldConstraints? Constraints = null, string? DeepLink = null, bool? Sensitive = null, IReadOnlyList<string>? Tags = null);

/// <summary>Constraints of a field (contract 3.3).</summary>
public sealed record FieldConstraints(long? Min = null, long? Max = null, int? MaxLength = null, int? MinLength = null, string? Pattern = null,
    IReadOnlyList<FieldOption>? Options = null, int? MaxItems = null);

/// <summary>An option of an <c>enum</c> field.</summary>
public sealed record FieldOption(string Value, string LabelKey, string Label);

/// <summary>A group / section of fields.</summary>
public sealed record FieldGroup(string Key, string LabelKey, string Label);

/// <summary>A deep link (contract 12).</summary>
public sealed record DeepLink(string Key, string LabelKey, string Label, string? Url = null, string? UrlTemplate = null);

/// <summary>A person value (contract 3.3 type <c>user</c>, 10.2 column <c>user</c>).</summary>
public sealed record UserRef(string Id, string? DisplayName, string? UserPrincipalName = null);

/// <summary>Body of <c>PATCH</c> (contract 3.4).</summary>
public sealed record PatchValues(Dictionary<string, JsonElement>? Values);
