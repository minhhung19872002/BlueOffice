using System.Net;
using System.Net.Security;
using System.Security.Claims;
using System.Security.Cryptography;
using System.Security.Cryptography.X509Certificates;
using System.Text.Json;
using BlueID.AspNetCore;
using BlueOffice.Domain;
using Microsoft.AspNetCore.Authentication;
using Microsoft.AspNetCore.Authentication.Cookies;
using Microsoft.AspNetCore.Authentication.JwtBearer;
using Microsoft.AspNetCore.Authentication.OpenIdConnect;
using Microsoft.Extensions.Options;
using Microsoft.IdentityModel.JsonWebTokens;
using Microsoft.IdentityModel.Protocols.OpenIdConnect;
using Microsoft.IdentityModel.Tokens;

namespace BlueOffice.Api.Auth;

/// <summary>
/// Sign-in through BlueID, the identity provider of the Blue suite (BlueID integration contract 1.25, <c>docs/05</c> of
/// the BlueID repository; set-up: <c>docs/deploy/blueid.md</c>). Section <c>BlueId</c>; on when <see cref="Issuer"/> is set.
/// </summary>
public sealed class BlueIdSettings
{
    /// <summary>Issuer exactly as discovery gives it (trailing <c>/</c>), e.g. <c>https://id.blue.test:54443/</c>.</summary>
    public string Issuer { get; set; } = "";

    /// <summary>The BlueOffice resource identifier (<c>aud</c> of its access tokens), e.g. <c>https://api.office.blue.test</c>.</summary>
    public string Resource { get; set; } = "";

    /// <summary>The confidential first-party client of BlueOffice (<c>private_key_jwt</c>).</summary>
    public string ClientId { get; set; } = "blueoffice";

    /// <summary>PEM file of the client's private key; the key never leaves BlueOffice (BlueID keeps the public JWKS only).</summary>
    public string KeyFile { get; set; } = "";

    /// <summary>Key id of the client key (the <c>kid</c> in the JWKS registered at BlueID).</summary>
    public string KeyId { get; set; } = "blueoffice-1";

    /// <summary>Bearer token BlueID sends with pushed events, when the resource is registered with one.</summary>
    public string? EventBearerToken { get; set; }

    /// <summary>Also pull events (RFC 8936) — for installs BlueID cannot push to.</summary>
    public bool PollEvents { get; set; }

    /// <summary>
    /// Where handled events and revocations are kept: <c>Database</c> (default), <c>Redis</c>, or <c>Memory</c>
    /// (one instance, and forgotten when it restarts while cookies live on; <see cref="BlueIdSharedStores"/>).
    /// </summary>
    public string SharedStore { get; set; } = BlueIdSharedStores.Database;

    /// <summary>Dev only: a root CA trusted for BlueID's certificate (Caddy's internal CA, BlueID docs/12 §3).</summary>
    public string? CaFile { get; set; }

    /// <summary>Dev only: <c>id.blue.test=127.0.0.1</c> — test domains without editing the hosts file.</summary>
    public string? DevHosts { get; set; }

    /// <summary>The public client of the BlueDoc / BlueSheet / BlueSlide desktop apps (contract 1.19 §3.1).</summary>
    public string DesktopClientId { get; set; } = "blueoffice-desktop";

    /// <summary>Licences (<c>lic</c>) that let a person use BlueOffice; any one is enough.</summary>
    public List<string> Licenses { get; set; } = ["office.standard"];

    /// <summary>Whether BlueID sign-in is configured.</summary>
    public bool Enabled => !string.IsNullOrWhiteSpace(Issuer);

    /// <summary>Scopes asked at sign-in (contract §3.3: OIDC scopes + the product's own).</summary>
    public static readonly string[] Scopes = ["openid", "profile", "email", "offline_access", OfficeRead, OfficeWrite];

    /// <summary>Scope: open and read documents.</summary>
    public const string OfficeRead = "office.read";

    /// <summary>Scope: edit, save versions, co-author, run scripts.</summary>
    public const string OfficeWrite = "office.write";

    /// <summary>Scope of the BlueAdmin centre only (contract 1.23 §3.5): valid at <c>/blueadmin</c> only.</summary>
    public const string OfficeAdmin = "office.admin";

    /// <summary>App role of BlueOffice administrators of a tenant.</summary>
    public const string AdminRole = "Office.Admin";
}

/// <summary>BFF sign-in, bearer tokens of the desktop apps, events and back-channel logout of BlueID.</summary>
public static class BlueIdSetup
{
    /// <summary>Policy scheme (named like the generic JWT scheme so every existing policy keeps working): a
    /// <c>Bearer</c> header goes to the BlueID access-token scheme, anything else to the session cookie.</summary>
    public const string PolicyScheme = JwtBearerDefaults.AuthenticationScheme;

    /// <summary>Session cookie of the web app (tokens stay on the server).</summary>
    public const string CookieScheme = "BlueOfficeSession";

    /// <summary>OpenID Connect handler that signs people in at BlueID.</summary>
    public const string OidcScheme = "BlueIdOidc";

    /// <summary>How long a session cookie lives without use.</summary>
    public static readonly TimeSpan SessionLifetime = TimeSpan.FromDays(14);

    /// <summary>
    /// How long a revocation is remembered: longer than any cookie it must refuse, not only the longest access token
    /// (the package's default, 75 minutes); contract 1.69 §7.5.
    /// </summary>
    public static readonly TimeSpan RevocationRetention = TimeSpan.FromDays(31);

    /// <summary>Header every cookie-authenticated write must carry (a cross-site form or image cannot send it).</summary>
    public const string CsrfHeader = "X-BlueOffice-Csrf";

    /// <summary>Registers BlueID (package <c>BlueID.AspNetCore</c>), the cookie session and the OIDC sign-in.</summary>
    public static AuthenticationBuilder AddBlueOfficeBlueId(this IServiceCollection services, BlueIdSettings settings, string? redisConnection = null)
    {
        if (string.IsNullOrWhiteSpace(settings.Resource))
        {
            throw new InvalidOperationException("BlueId:Resource is required with BlueId:Issuer.");
        }

        var pem = File.Exists(settings.KeyFile)
            ? File.ReadAllText(settings.KeyFile)
            : throw new InvalidOperationException($"BlueId:KeyFile '{settings.KeyFile}' is not readable (private key of the BlueOffice client).");
        var key = RSA.Create();
        key.ImportFromPem(pem);
        services.AddSingleton(settings);
        services.AddSingleton(new BlueIdClientKey(key, settings.KeyId));
        services.TryAddBlueIdBackchannel(settings);
        services.AddScoped<IBlueIdEventHandler, BlueOfficeEventHandler>();
        services.AddScoped<IBlueIdTenantStatusProvider, BlueOfficeTenantStatus>();
        // Before AddBlueId, which keeps stores already registered (several instances share them).
        services.AddBlueIdSharedStores(settings.SharedStore, redisConnection);

        services.AddBlueId(o =>
        {
            o.Issuer = settings.Issuer;
            o.Resource = settings.Resource;
            o.ClientId = settings.ClientId;
            o.PrivateKeyPem = pem;
            o.KeyId = settings.KeyId;
            o.EventBearerToken = settings.EventBearerToken;
            o.PollEvents = settings.PollEvents;
            o.RevocationRetention = RevocationRetention;
        });
        services.AddOptions<BlueIdOptions>().Configure<BlueIdBackchannel>((o, h) => o.BackchannelHandler = h.Handler);

        // Browsers cannot set headers on WebSocket requests: the desktop apps' token comes as ?access_token= on /collab only.
        // The package's own events stay (revocation check, insufficient_claims), wrapped not replaced.
        services.PostConfigure<JwtBearerOptions>(BlueIdDefaults.Scheme, o =>
        {
            var inner = o.Events?.OnMessageReceived;
            o.Events ??= new JwtBearerEvents();
            o.Events.OnMessageReceived = async ctx =>
            {
                if (inner is not null)
                {
                    await inner(ctx);
                }

                if (ctx.Token is null && ctx.HttpContext.Request.Path.StartsWithSegments("/collab")
                    && ctx.Request.Query.TryGetValue("access_token", out var t))
                {
                    ctx.Token = t;
                }
            };
        });

        var builder = services.AddAuthentication(o =>
            {
                o.DefaultScheme = PolicyScheme;
                o.DefaultChallengeScheme = PolicyScheme;
            })
            .AddPolicyScheme(PolicyScheme, null, o => o.ForwardDefaultSelector = ctx =>
                ctx.Request.Headers.Authorization.ToString().StartsWith("Bearer ", StringComparison.OrdinalIgnoreCase)
                || (ctx.Request.Path.StartsWithSegments("/collab") && ctx.Request.Query.ContainsKey("access_token"))
                    ? BlueIdDefaults.Scheme
                    : CookieScheme)
            .AddCookie(CookieScheme, o =>
            {
                o.Cookie.Name = "__Host-bo_session";
                o.Cookie.HttpOnly = true;
                o.Cookie.SecurePolicy = CookieSecurePolicy.Always;
                o.Cookie.SameSite = SameSiteMode.Lax;
                o.Cookie.Path = "/";
                o.ExpireTimeSpan = SessionLifetime;
                o.SlidingExpiration = true;

                // The API answers 401/403 itself; the web app goes to /api/auth/signin.
                o.Events.OnRedirectToLogin = ctx =>
                {
                    ctx.Response.StatusCode = StatusCodes.Status401Unauthorized;
                    return Task.CompletedTask;
                };
                o.Events.OnRedirectToAccessDenied = ctx =>
                {
                    ctx.Response.StatusCode = StatusCodes.Status403Forbidden;
                    return Task.CompletedTask;
                };
                o.Events.OnValidatePrincipal = async ctx =>
                {
                    // Revoked by a BlueID event or back-channel logout (user disabled, sessions revoked, tenant suspended…):
                    // the local session ends with the BlueID one (contract §6, §7.5).
                    var revocations = ctx.HttpContext.RequestServices.GetRequiredService<IBlueIdRevocations>();
                    if (ctx.Principal is not { } p || p.FindFirstValue("tid") is not { Length: > 0 }
                        || await revocations.CheckAsync(p, ctx.HttpContext.RequestAborted) is not null)
                    {
                        ctx.RejectPrincipal();
                        await ctx.HttpContext.SignOutAsync(CookieScheme);
                    }
                };
            })
            .AddOpenIdConnect(OidcScheme, o =>
            {
                o.Authority = settings.Issuer;
                o.ClientId = settings.ClientId;
                o.ResponseType = OpenIdConnectResponseType.Code;
                o.UsePkce = true;
                o.MapInboundClaims = false;
                o.SaveTokens = true;
                o.GetClaimsFromUserInfoEndpoint = false;
                o.SignInScheme = CookieScheme;
                o.CallbackPath = "/signin-oidc";
                o.SignedOutCallbackPath = "/signout-callback-oidc";
                o.Scope.Clear();
                foreach (var s in BlueIdSettings.Scopes)
                {
                    o.Scope.Add(s);
                }

                o.TokenValidationParameters.NameClaimType = "name";

                // A user-level revocation applies to sign-ins at or before the event (contract §7.5): keep iat.
                o.ClaimActions.Remove("iat");
                o.Events.OnRedirectToIdentityProvider = ctx =>
                {
                    ctx.ProtocolMessage.SetParameter("resource", settings.Resource);
                    ctx.ProtocolMessage.SetParameter("claims", ClaimsRequest(ctx.Properties.Items.TryGetValue("claims", out var c) ? c : null));
                    return Task.CompletedTask;
                };
                // The web app signs out with fetch (it cannot follow a cross-origin redirect): with Accept: application/json the
                // end-session URL of BlueID comes back as JSON and the app navigates there itself.
                o.Events.OnRedirectToIdentityProviderForSignOut = async ctx =>
                {
                    if (ctx.Request.Headers.Accept.ToString().Contains("application/json", StringComparison.OrdinalIgnoreCase))
                    {
                        ctx.Response.StatusCode = StatusCodes.Status200OK;
                        await ctx.Response.WriteAsJsonAsync(new { url = ctx.ProtocolMessage.CreateLogoutRequestUrl() });
                        ctx.HandleResponse();
                    }
                };
                o.Events.OnPushAuthorization = async ctx =>
                {
                    var issuer = (await ctx.Options.ConfigurationManager!.GetConfigurationAsync(ctx.HttpContext.RequestAborted)).Issuer;
                    ctx.ProtocolMessage.ClientSecret = null;
                    ctx.ProtocolMessage.ClientAssertionType = BlueIdClientKey.AssertionType;
                    ctx.ProtocolMessage.ClientAssertion = ctx.HttpContext.RequestServices.GetRequiredService<BlueIdClientKey>().Assertion(settings.ClientId, issuer);
                    ctx.HandleClientAuthentication();
                };
                o.Events.OnAuthorizationCodeReceived = async ctx =>
                {
                    // private_key_jwt (RFC 7523, contract §4): no shared secret leaves BlueOffice.
                    var issuer = (await ctx.Options.ConfigurationManager!.GetConfigurationAsync(ctx.HttpContext.RequestAborted)).Issuer;
                    ctx.TokenEndpointRequest!.ClientSecret = null;
                    ctx.TokenEndpointRequest.ClientAssertionType = BlueIdClientKey.AssertionType;
                    ctx.TokenEndpointRequest.ClientAssertion = ctx.HttpContext.RequestServices.GetRequiredService<BlueIdClientKey>().Assertion(settings.ClientId, issuer);
                    ctx.TokenEndpointRequest.SetParameter("resource", settings.Resource);
                };
                o.Events.OnTokenValidated = ctx =>
                {
                    var identity = (ClaimsIdentity)ctx.Principal!.Identity!;

                    // Licences and app roles are in the access token of the resource, not in the ID token (contract §5.3).
                    // That token came straight from BlueID's token endpoint over TLS in this exchange.
                    if (ctx.TokenEndpointResponse?.AccessToken is { Length: > 0 } at)
                    {
                        var jwt = new JsonWebToken(at);
                        foreach (var name in new[] { "lic", "roles", "bid_admin_roles", "scp" })
                        {
                            foreach (var v in StringList(jwt, name))
                            {
                                if (!identity.HasClaim(name, v))
                                {
                                    identity.AddClaim(new Claim(name, v));
                                }
                            }
                        }
                    }

                    if (identity.FindFirst("tid")?.Value is not { Length: > 0 })
                    {
                        ctx.Fail("no_tenant");
                    }
                    else if (!HasLicense(ctx.Principal, settings))
                    {
                        ctx.Fail("license_required");
                    }

                    return Task.CompletedTask;
                };
                o.Events.OnRemoteFailure = ctx =>
                {
                    ctx.HandleResponse();
                    var reason = ctx.Failure?.Message is "license_required" or "no_tenant" ? ctx.Failure.Message : "signin_failed";
                    ctx.Response.Redirect("/?signin_error=" + Uri.EscapeDataString(reason));
                    return Task.CompletedTask;
                };
            });
        services.AddOptions<OpenIdConnectOptions>(OidcScheme).Configure<BlueIdBackchannel>((o, h) => o.BackchannelHttpHandler = h.Handler);
        return builder;
    }

    /// <summary>
    /// After authorization: binds the scope's tenant to the token's <c>tid</c> (every BlueOffice table is filtered by it),
    /// refuses people without a BlueOffice licence, keeps <c>office.admin</c> tokens to <c>/blueadmin</c> and checks the
    /// anti-CSRF header on cookie writes. Without BlueID the install's single tenant (<c>""</c>) is bound for users.
    /// </summary>
    public static IApplicationBuilder UseBlueOfficeTenancy(this IApplicationBuilder app) => app.Use(async (ctx, next) =>
    {
        var user = ctx.User;
        var settings = ctx.RequestServices.GetService<BlueIdSettings>();
        if (user.Identity?.IsAuthenticated == true && user.FindFirst(AuthSetup.HostClaim) is null && user.FindFirst(AuthSetup.ApiKeyClaim) is null)
        {
            var tid = user.FindFirstValue("tid");

            // /blueadmin/v1 was authorized by the BlueAdmin gate (its own error envelope).
            var adminContract = ctx.Request.Path.StartsWithSegments(BlueAdmin.BlueAdminContract.Prefix);
            if (settings is not null && !adminContract)
            {
                var problem = Gate(ctx, user, settings);
                if (problem is null && user.FindFirstValue("idtyp") != "app" && user.FindFirstValue("sub") is { } sub
                    && await BlueAdmin.UserAccess.IsBlockedAsync(ctx, tid!, sub))
                {
                    // An administrator of the organization blocked this person (BlueAdmin card / offboarding).
                    problem = Problem(StatusCodes.Status403Forbidden, "access_blocked", "Your organization blocked your access to BlueOffice.");
                }

                if (problem is not null)
                {
                    await problem.ExecuteAsync(ctx);
                    return;
                }
            }

            ctx.RequestServices.GetRequiredService<TenantContext>().Use(tid ?? "");
        }

        await next();
    });

    private static IResult? Gate(HttpContext ctx, ClaimsPrincipal user, BlueIdSettings settings)
    {
        if (user.FindFirstValue("tid") is not { Length: > 0 })
        {
            return Problem(StatusCodes.Status401Unauthorized, "no_tenant", "The token carries no tenant.");
        }

        var adminCentre = ctx.Request.Path.StartsWithSegments("/blueadmin");
        var scopes = Scopes(user);
        if (scopes.Contains(BlueIdSettings.OfficeAdmin) && !adminCentre)
        {
            // Contract 1.23 §3.5: the admin centre's token is for the admin contract only.
            return Problem(StatusCodes.Status403Forbidden, "forbidden", "This token is only valid for the administration contract.");
        }

        var isApp = user.FindFirstValue("idtyp") == "app";
        if (!adminCentre && !isApp && !HasLicense(user, settings))
        {
            return Problem(StatusCodes.Status403Forbidden, "license_required", "No BlueOffice licence is assigned to this account.");
        }

        var cookie = !ctx.Request.Headers.Authorization.ToString().StartsWith("Bearer ", StringComparison.OrdinalIgnoreCase)
            && !ctx.Request.Query.ContainsKey("access_token");
        if (cookie && !HttpMethods.IsGet(ctx.Request.Method) && !HttpMethods.IsHead(ctx.Request.Method) && !HttpMethods.IsOptions(ctx.Request.Method)
            && !ctx.Request.Headers.ContainsKey(CsrfHeader))
        {
            return Problem(StatusCodes.Status403Forbidden, "csrf", $"Missing {CsrfHeader} header.");
        }

        return null;
    }

    /// <summary>Whether the person holds one of the BlueOffice licences (<c>lic</c>, contract §5.3).</summary>
    public static bool HasLicense(ClaimsPrincipal user, BlueIdSettings settings) =>
        user.FindAll("lic").SelectMany(c => SplitList(c.Value)).Any(settings.Licenses.Contains);

    /// <summary>Whether the person administers BlueOffice in their tenant: app role <c>Office.Admin</c>, or <c>GLOBAL_ADMIN</c> or
    /// <c>OFFICE_ADMIN</c> (BlueID contract 1.27 §3.1, whole tenant only) in <c>bid_admin_roles</c>.</summary>
    public static bool IsOfficeAdmin(ClaimsPrincipal user) =>
        user.FindAll("roles").SelectMany(c => SplitList(c.Value)).Contains(BlueIdSettings.AdminRole)
        || user.FindAll("bid_admin_roles").SelectMany(c => SplitList(c.Value)).Any(r => r is "GLOBAL_ADMIN" or "OFFICE_ADMIN");

    /// <summary>Scopes of a principal (<c>scp</c>, space separated, possibly repeated).</summary>
    public static HashSet<string> Scopes(ClaimsPrincipal user) =>
        user.FindAll("scp").SelectMany(c => c.Value.Split(' ', StringSplitOptions.RemoveEmptyEntries)).ToHashSet(StringComparer.Ordinal);

    /// <summary>
    /// Sign-in and session endpoints of the web app: <c>GET /api/auth/signin?returnUrl=&amp;claims=</c>,
    /// <c>POST /api/auth/signout</c>, <c>GET /api/auth/session</c>, the public client of the desktop apps
    /// (<c>GET /api/auth/desktop</c>), BlueID events (<c>/blueid/events</c>), back-channel logout and tenant status.
    /// </summary>
    public static void MapBlueIdEndpoints(this IEndpointRouteBuilder app, BlueIdSettings settings)
    {
        // returnUrl: a local path only (no open redirect); claims: the base64url demand of an insufficient_claims answer (§7.6).
        app.MapGet("/api/auth/signin", (string? returnUrl, string? claims) =>
        {
            var props = new AuthenticationProperties { RedirectUri = IsLocal(returnUrl) ? returnUrl : "/" };
            if (claims is { Length: > 0 and < 2048 })
            {
                props.Items["claims"] = claims;
            }

            return Results.Challenge(props, [OidcScheme]);
        }).AllowAnonymous();

        // RP-initiated logout (contract §6) with id_token_hint, so BlueID ends its session without asking.
        app.MapPost("/api/auth/signout", (HttpContext ctx) =>
        {
            if (!ctx.Request.Headers.ContainsKey(CsrfHeader))
            {
                return Results.StatusCode(StatusCodes.Status403Forbidden);
            }

            return Results.SignOut(new AuthenticationProperties { RedirectUri = "/" }, [CookieScheme, OidcScheme]);
        }).AllowAnonymous();

        app.MapGet("/api/auth/session", async (HttpContext ctx) =>
        {
            var result = await ctx.AuthenticateAsync(CookieScheme);
            if (!result.Succeeded || result.Principal is not { } p)
            {
                return Results.Ok(new { signedIn = false, signIn = "/api/auth/signin" });
            }

            return Results.Ok(new
            {
                signedIn = true,
                sub = p.FindFirstValue("sub"),
                tid = p.FindFirstValue("tid"),
                name = p.FindFirstValue("name"),
                email = p.FindFirstValue("email"),
                admin = IsOfficeAdmin(p),
                support = p.FindFirstValue("amr") == "support",
                csrfHeader = CsrfHeader,
            });
        }).AllowAnonymous();

        // The desktop apps sign in as the public client (PKCE S256, loopback redirect on any port; contract 1.19 §3.1).
        app.MapGet("/api/auth/desktop", () => Results.Ok(new
        {
            issuer = settings.Issuer,
            clientId = settings.DesktopClientId,
            resource = settings.Resource,
            scope = string.Join(' ', BlueIdSettings.Scopes),
            redirectPath = "/oauth/callback",
        })).AllowAnonymous();

        app.MapBlueIdEvents("/blueid/events");
        app.MapBlueIdTenantStatus("/blueid/tenants/{tid}/status");
        app.MapPost("/blueid/backchannel-logout", BackchannelLogoutAsync).AllowAnonymous().DisableAntiforgery();
    }

    // OIDC Back-Channel Logout 1.0 §2.6 (contract §6): typ logout+jwt, aud = client id, the logout event, sid, no nonce.
    private static async Task<IResult> BackchannelLogoutAsync(HttpContext http, BlueIdSettings settings, IBlueIdRevocations revocations, ILoggerFactory logs)
    {
        if (!http.Request.HasFormContentType)
        {
            return Results.BadRequest();
        }

        var form = await http.Request.ReadFormAsync(http.RequestAborted);
        var token = form["logout_token"].ToString();
        var oidc = http.RequestServices.GetRequiredService<IOptionsMonitor<OpenIdConnectOptions>>().Get(OidcScheme);
        var config = await oidc.ConfigurationManager!.GetConfigurationAsync(http.RequestAborted);
        var result = await new JsonWebTokenHandler().ValidateTokenAsync(token, new TokenValidationParameters
        {
            ValidIssuer = config.Issuer,
            ValidAudience = settings.ClientId,
            IssuerSigningKeys = config.SigningKeys,
            ValidAlgorithms = [SecurityAlgorithms.RsaSha256, SecurityAlgorithms.EcdsaSha256],
            ValidTypes = ["logout+jwt"],
            ClockSkew = TimeSpan.FromSeconds(60),
        });
        if (!result.IsValid || result.SecurityToken is not JsonWebToken jwt || !HasLogoutEvent(jwt)
            || jwt.TryGetPayloadValue<string>("nonce", out _) || !jwt.TryGetPayloadValue<string>("sid", out var sid) || string.IsNullOrEmpty(sid))
        {
            logs.CreateLogger("BlueOffice.BlueId").LogWarning("Refused a logout token: {Error}", result.Exception?.Message ?? "claims");
            return Results.BadRequest();
        }

        await revocations.RevokeSessionsAsync([sid], DateTimeOffset.UtcNow, "sessions_revoked", http.RequestAborted);
        return Results.Ok();
    }

    private static bool HasLogoutEvent(JsonWebToken jwt)
    {
        if (!jwt.TryGetClaim("events", out var claim))
        {
            return false;
        }

        try
        {
            using var doc = JsonDocument.Parse(claim.Value);
            return doc.RootElement.ValueKind == JsonValueKind.Object
                && doc.RootElement.TryGetProperty("http://schemas.openid.net/event/backchannel-logout", out _);
        }
        catch (JsonException)
        {
            return false;
        }
    }

    private static bool IsLocal(string? url) =>
        url is { Length: > 0 } && url[0] == '/' && (url.Length == 1 || (url[1] != '/' && url[1] != '\\'));

    // {"access_token":{"xms_cc":{"values":["cp1"]}, "nbf": …}}: always cp1 (§7.6); nbf only from a well-formed demand.
    private static string ClaimsRequest(string? demandBase64Url)
    {
        var accessToken = new Dictionary<string, object> { ["xms_cc"] = new { values = new[] { "cp1" } } };
        if (demandBase64Url is not null)
        {
            try
            {
                using var doc = JsonDocument.Parse(Base64UrlEncoder.Decode(demandBase64Url));
                if (doc.RootElement.TryGetProperty("access_token", out var at) && at.TryGetProperty("nbf", out var nbf))
                {
                    accessToken["nbf"] = nbf.Clone();
                }
            }
            catch (Exception e) when (e is JsonException or FormatException or ArgumentException)
            {
                // Not a demand from our API: sign in without it.
            }
        }

        return JsonSerializer.Serialize(new { access_token = accessToken });
    }

    // amr, roles, lic, groups are JSON arrays since 1.18 but older tokens wrote one value as a string (§5.3): accept both.
    private static IEnumerable<string> StringList(JsonWebToken jwt, string name)
    {
        if (!jwt.TryGetClaim(name, out _))
        {
            return [];
        }

        return jwt.Claims.Where(c => c.Type == name).SelectMany(c => name == "scp" ? c.Value.Split(' ', StringSplitOptions.RemoveEmptyEntries) : [c.Value]);
    }

    private static IEnumerable<string> SplitList(string value) =>
        value.StartsWith('[') ? (JsonSerializer.Deserialize<string[]>(value) ?? []) : [value];

    private static IResult Problem(int status, string code, string message) =>
        Results.Json(new { success = false, data = (object?)null, message, errors = new[] { new { code, field = (string?)null } } }, statusCode: status);

    private static void TryAddBlueIdBackchannel(this IServiceCollection services, BlueIdSettings settings)
    {
        if (services.All(d => d.ServiceType != typeof(BlueIdBackchannel)))
        {
            services.AddSingleton(new BlueIdBackchannel(CreateHandler(settings)));
        }
    }

    // Dev: trust only the Caddy internal CA for BlueID's certificate, and map test domains (BlueID docs/12 §3).
    private static HttpMessageHandler CreateHandler(BlueIdSettings settings)
    {
        var handler = new SocketsHttpHandler();
        var hosts = (settings.DevHosts ?? "").Split(',', StringSplitOptions.RemoveEmptyEntries | StringSplitOptions.TrimEntries)
            .Select(p => p.Split('=', 2)).Where(p => p.Length == 2)
            .ToDictionary(p => p[0], p => IPAddress.Parse(p[1]), StringComparer.OrdinalIgnoreCase);
        if (hosts.Count > 0)
        {
            handler.ConnectCallback = async (ctx, ct) =>
            {
                var socket = new System.Net.Sockets.Socket(System.Net.Sockets.SocketType.Stream, System.Net.Sockets.ProtocolType.Tcp);
                try
                {
                    await (hosts.TryGetValue(ctx.DnsEndPoint.Host, out var ip)
                        ? socket.ConnectAsync(new IPEndPoint(ip, ctx.DnsEndPoint.Port), ct)
                        : socket.ConnectAsync(ctx.DnsEndPoint, ct));
                    return new System.Net.Sockets.NetworkStream(socket, ownsSocket: true);
                }
                catch
                {
                    socket.Dispose();
                    throw;
                }
            };
        }

        if (settings.CaFile is { Length: > 0 } file)
        {
            var ca = X509CertificateLoader.LoadCertificateFromFile(file);
            handler.SslOptions.RemoteCertificateValidationCallback = (_, cert, chain, errors) =>
            {
                if (errors == SslPolicyErrors.None)
                {
                    return true;
                }

                if (cert is null || chain is null)
                {
                    return false;
                }

                using var custom = new X509Chain();
                custom.ChainPolicy.TrustMode = X509ChainTrustMode.CustomRootTrust;
                custom.ChainPolicy.CustomTrustStore.Add(ca);
                custom.ChainPolicy.RevocationMode = X509RevocationMode.NoCheck;
                foreach (var element in chain.ChainElements)
                {
                    custom.ChainPolicy.ExtraStore.Add(element.Certificate);
                }

                using var leaf = new X509Certificate2(cert);
                return custom.Build(leaf);
            };
        }

        return handler;
    }
}

/// <summary>The HTTP handler every call to BlueID goes through (tests give the fake BlueID's handler).</summary>
public sealed record BlueIdBackchannel(HttpMessageHandler Handler);

/// <summary>The client's private key: signs <c>private_key_jwt</c> client assertions (RFC 7523, contract §4).</summary>
public sealed class BlueIdClientKey(RSA key, string keyId)
{
    /// <summary>RFC 7523 client assertion type.</summary>
    public const string AssertionType = "urn:ietf:params:oauth:client-assertion-type:jwt-bearer";

    /// <summary>iss = sub = client id, aud = issuer, unique jti, two minutes, <c>typ client-authentication+jwt</c>.</summary>
    public string Assertion(string clientId, string issuer) => new JsonWebTokenHandler().CreateToken(new SecurityTokenDescriptor
    {
        Issuer = clientId,
        Audience = issuer,
        Expires = DateTime.UtcNow.AddMinutes(2),
        TokenType = "client-authentication+jwt",
        Claims = new Dictionary<string, object> { ["sub"] = clientId, ["jti"] = Guid.NewGuid().ToString("N") },
        SigningCredentials = new SigningCredentials(new RsaSecurityKey(key) { KeyId = keyId }, SecurityAlgorithms.RsaSha256),
    });
}
