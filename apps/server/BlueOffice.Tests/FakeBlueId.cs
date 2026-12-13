using System.Net;
using System.Security.Cryptography;
using System.Text;
using System.Text.Json;
using Microsoft.IdentityModel.JsonWebTokens;
using Microsoft.IdentityModel.Tokens;

namespace BlueOffice.Tests;

/// <summary>
/// A BlueID that exists only in the tests, issuing what the integration contract 1.26 says (BlueID docs/05): discovery,
/// JWKS (RSA + EC), access tokens <c>typ at+jwt</c> with <c>aud</c> = the BlueOffice resource and <c>tid</c>/<c>lic</c>/
/// <c>roles</c>/<c>scp</c>, security event tokens, logout tokens, tenant status tokens, and a token endpoint for the
/// BFF's authorization code (PKCE S256 and the <c>private_key_jwt</c> assertion checked). Reached through <see cref="Handler"/>.
/// </summary>
public sealed class FakeBlueId
{
    /// <summary>Issuer (trailing slash, as discovery gives it).</summary>
    public const string Issuer = "https://id.blue.test/";

    /// <summary>The BlueOffice resource (contract 1.26 §3.1, dev identifier).</summary>
    public const string Resource = "https://api.office.blue.test";

    /// <summary>BlueAdmin's resource (<c>BID_RESOURCE_ADMIN</c>, contract 1.38 §3.5 <c>launcher.read</c>).</summary>
    public const string AdminResource = "https://api.admin.blue.test";

    /// <summary>The BlueOffice confidential client.</summary>
    public const string ClientId = "blueoffice";

    /// <summary>Key id of the client key.</summary>
    public const string ClientKeyId = "blueoffice-test-1";

    /// <summary>Two tenants.</summary>
    public const string TenantA = "0b9f3c1e-0000-4000-8000-00000000000a", TenantB = "0b9f3c1e-0000-4000-8000-00000000000b";

    private const string Kid = "blueid-test-rsa", EcKid = "blueid-test-ec";
    private readonly RSA _signing = RSA.Create(2048);
    private readonly ECDsa _ec = ECDsa.Create(ECCurve.NamedCurves.nistP256);
    private readonly Dictionary<string, (Person Who, string Challenge, string? Nonce, string RedirectUri)> _codes = [];
    private readonly Lock _gate = new();

    /// <summary>The product's client key (BlueOffice signs client assertions with it).</summary>
    public RSA ClientKey { get; } = RSA.Create(2048);

    /// <summary>Back channel to this BlueID.</summary>
    public HttpMessageHandler Handler => new FakeHandler(this);

    /// <summary>PEM of the client key, for <c>BlueId:KeyFile</c>.</summary>
    public string ClientKeyPem() => ClientKey.ExportPkcs8PrivateKeyPem();

    /// <summary>Settings that switch a <see cref="TestApp"/> to BlueID (key written under <paramref name="dir"/>).</summary>
    public Dictionary<string, string?> Settings(string dir)
    {
        var keyFile = Path.Combine(dir, "blueoffice.key.pem");
        File.WriteAllText(keyFile, ClientKeyPem());
        return new Dictionary<string, string?>
        {
            ["BlueId:Issuer"] = Issuer,
            ["BlueId:Resource"] = Resource,
            ["BlueId:ClientId"] = ClientId,
            ["BlueId:KeyFile"] = keyFile,
            ["BlueId:KeyId"] = ClientKeyId,
        };
    }

    /// <summary>An access token for BlueOffice (contract §5.3).</summary>
    public string AccessToken(Person p, string? audience = null, string? scope = null, string[]? adminRoles = null, DateTime? issuedAt = null, object? act = null, string acct = "member")
    {
        var now = issuedAt ?? DateTime.UtcNow;
        var claims = new Dictionary<string, object>
        {
            ["iss"] = Issuer,
            ["aud"] = audience ?? Resource,
            ["sub"] = p.Sub,
            ["tid"] = p.Tenant,
            ["acct"] = acct,
            ["idtyp"] = "user",
            ["sid"] = p.Sid,
            ["jti"] = Guid.NewGuid().ToString("N"),
            ["client_id"] = ClientId,
            ["scp"] = scope ?? "office.read office.write",
            ["roles"] = p.Roles,
            ["lic"] = p.Licenses,
            ["name"] = p.Name,
            ["preferred_username"] = p.Upn,
            ["email"] = p.Upn,
            ["ver"] = "1.0",
            ["iat"] = Epoch(now),
            ["nbf"] = Epoch(now),
            ["exp"] = Epoch(now.AddMinutes(15)),
            ["auth_time"] = Epoch(now),
        };
        if (adminRoles is not null)
        {
            claims["bid_admin_roles"] = adminRoles;
        }

        if (act is not null)
        {
            claims["act"] = act;
            claims["amr"] = new[] { "support" };
        }

        return Sign("at+jwt", claims);
    }

    /// <summary>An application token (client credentials, <c>idtyp = app</c>) — e.g. BlueAdmin's (contract 1.23 §3.5).</summary>
    public string AppToken(string tenant, string clientId, string[] roles)
    {
        var now = DateTime.UtcNow;
        return Sign("at+jwt", new Dictionary<string, object>
        {
            ["iss"] = Issuer,
            ["aud"] = Resource,
            ["sub"] = "sp-" + clientId,
            ["tid"] = tenant,
            ["idtyp"] = "app",
            ["client_id"] = clientId,
            ["roles"] = roles,
            ["jti"] = Guid.NewGuid().ToString("N"),
            ["ver"] = "1.0",
            ["iat"] = Epoch(now),
            ["nbf"] = Epoch(now),
            ["exp"] = Epoch(now.AddMinutes(15)),
        });
    }

    /// <summary>A security event token (contract §7.1), one event <c>urn:blueid:event:{type}:v1</c>.</summary>
    public string SecurityEvent(string type, string subjectType, string subjectId, long seq, string tenant, Dictionary<string, object>? payload = null, DateTimeOffset? toe = null)
    {
        var now = DateTimeOffset.UtcNow;
        return Sign("secevent+jwt", new Dictionary<string, object>
        {
            ["iss"] = Issuer,
            ["aud"] = Resource,
            ["iat"] = now.ToUnixTimeSeconds(),
            ["jti"] = Guid.NewGuid().ToString(),
            ["toe"] = (toe ?? now).ToUnixTimeSeconds(),
            ["txn"] = Guid.NewGuid().ToString("N"),
            ["sub_id"] = new Dictionary<string, object> { ["format"] = "opaque", ["id"] = subjectId },
            ["tid"] = tenant,
            ["bid_subject_type"] = subjectType,
            ["bid_seq"] = seq,
            ["events"] = new Dictionary<string, object> { [$"urn:blueid:event:{type}:v1"] = payload ?? new Dictionary<string, object>() },
        });
    }

    /// <summary>A back-channel logout token (contract §6).</summary>
    public string LogoutToken(Person p, bool withNonce = false)
    {
        var now = DateTimeOffset.UtcNow;
        var claims = new Dictionary<string, object>
        {
            ["iss"] = Issuer,
            ["aud"] = ClientId,
            ["iat"] = now.ToUnixTimeSeconds(),
            ["exp"] = now.AddMinutes(2).ToUnixTimeSeconds(),
            ["jti"] = Guid.NewGuid().ToString(),
            ["sub"] = p.Sub,
            ["sid"] = p.Sid,
            ["tid"] = p.Tenant,
            ["events"] = new Dictionary<string, object> { ["http://schemas.openid.net/event/backchannel-logout"] = new Dictionary<string, object>() },
        };
        if (withNonce)
        {
            claims["nonce"] = "n";
        }

        return Sign("logout+jwt", claims);
    }

    /// <summary>BlueID's tenant status question (contract §7.7).</summary>
    public string StatusToken(string tid)
    {
        var now = DateTimeOffset.UtcNow;
        return Sign("blueid-status+jwt", new Dictionary<string, object>
        {
            ["iss"] = Issuer,
            ["aud"] = Resource,
            ["tid"] = tid,
            ["iat"] = now.ToUnixTimeSeconds(),
            ["nbf"] = now.ToUnixTimeSeconds(),
            ["exp"] = now.AddMinutes(1).ToUnixTimeSeconds(),
            ["jti"] = Guid.NewGuid().ToString(),
        });
    }

    /// <summary>What the browser does at BlueID: the person signs in, BlueID answers with a code for the redirect URI.</summary>
    public string Authorize(Uri authorizeUrl, Person who)
    {
        var q = System.Web.HttpUtility.ParseQueryString(authorizeUrl.Query);
        if (q["response_type"] != "code" || q["code_challenge_method"] != "S256" || string.IsNullOrEmpty(q["code_challenge"]))
        {
            throw new InvalidOperationException("Authorization request without code + PKCE S256 (contract §4).");
        }

        if (q["resource"] != Resource)
        {
            throw new InvalidOperationException("Authorization request without resource (contract §3.2).");
        }

        var code = Guid.NewGuid().ToString("N");
        lock (_gate)
        {
            _codes[code] = (who, q["code_challenge"]!, q["nonce"], q["redirect_uri"]!);
        }

        return code;
    }

    /// <summary>Token exchanges BlueID answered (contract §9).</summary>
    public int Exchanges;

    // Token Exchange (contract §9) as 1.38 §3.5 allows it to a Blue product's own application: launcher.read of BlueAdmin, members only.
    private string Exchange(Dictionary<string, string> form)
    {
        CheckClientAssertion(form.GetValueOrDefault("client_assertion_type"), form.GetValueOrDefault("client_assertion"));
        if (form.GetValueOrDefault("resource") != AdminResource)
        {
            throw new BadRequest("invalid_target");
        }

        if (form.GetValueOrDefault("scope") is { Length: > 0 } scope && scope != "launcher.read")
        {
            throw new BadRequest("invalid_scope");
        }

        var subject = new Microsoft.IdentityModel.JsonWebTokens.JsonWebToken(form.GetValueOrDefault("subject_token") ?? throw new BadRequest("invalid_request"));
        if (!subject.Audiences.Contains(Resource) || subject.ValidTo < DateTime.UtcNow
            || !subject.TryGetPayloadValue<string>("acct", out var acct) || acct == "guest")
        {
            throw new BadRequest("invalid_grant");
        }

        Interlocked.Increment(ref Exchanges);
        var now = DateTime.UtcNow;
        return JsonSerializer.Serialize(new
        {
            access_token = Sign("at+jwt", new Dictionary<string, object>
            {
                ["iss"] = Issuer,
                ["aud"] = AdminResource,
                ["sub"] = subject.Subject,
                ["tid"] = subject.GetPayloadValue<string>("tid"),
                ["acct"] = acct,
                ["scp"] = "launcher.read",
                ["act"] = new Dictionary<string, object> { ["client_id"] = ClientId },
                ["iat"] = Epoch(now),
                ["nbf"] = Epoch(now),
                ["exp"] = Epoch(now.AddMinutes(15)),
            }),
            issued_token_type = "urn:ietf:params:oauth:token-type:access_token",
            token_type = "Bearer",
            expires_in = 900,
        });
    }

    /// <summary>People BlueID's directory API knows (<c>GET /directory/v1/users/{sub}</c>), whether or not they signed in to BlueOffice.</summary>
    public HashSet<string> Directory { get; } = new(StringComparer.Ordinal);

    private string Token(Dictionary<string, string> form)
    {
        if (form.GetValueOrDefault("grant_type") == "client_credentials")
        {
            // The product's own application (directory reads): an app token of the asked tenant.
            CheckClientAssertion(form.GetValueOrDefault("client_assertion_type"), form.GetValueOrDefault("client_assertion"));
            return JsonSerializer.Serialize(new
            {
                access_token = AppToken(form.GetValueOrDefault("tenant") ?? TenantA, ClientId, []),
                token_type = "Bearer",
                expires_in = 300,
            });
        }

        if (form.GetValueOrDefault("grant_type") == "urn:ietf:params:oauth:grant-type:token-exchange")
        {
            return Exchange(form);
        }

        if (form.GetValueOrDefault("grant_type") != "authorization_code")
        {
            throw new BadRequest("unsupported_grant_type");
        }

        CheckClientAssertion(form.GetValueOrDefault("client_assertion_type"), form.GetValueOrDefault("client_assertion"));
        if (form.GetValueOrDefault("resource") != Resource)
        {
            throw new BadRequest("invalid_target");
        }

        (Person Who, string Challenge, string? Nonce, string RedirectUri) pending;
        lock (_gate)
        {
            if (!_codes.Remove(form.GetValueOrDefault("code") ?? "", out pending))
            {
                throw new BadRequest("invalid_grant");
            }
        }

        var verifier = form.GetValueOrDefault("code_verifier") ?? "";
        if (Base64UrlEncoder.Encode(SHA256.HashData(Encoding.ASCII.GetBytes(verifier))) != pending.Challenge
            || form.GetValueOrDefault("redirect_uri") != pending.RedirectUri)
        {
            throw new BadRequest("invalid_grant");
        }

        var now = DateTime.UtcNow;
        var p = pending.Who;
        var id = new Dictionary<string, object>
        {
            ["iss"] = Issuer,
            ["aud"] = ClientId,
            ["sub"] = p.Sub,
            ["tid"] = p.Tenant,
            ["acct"] = "member",
            ["sid"] = p.Sid,
            ["name"] = p.Name,
            ["preferred_username"] = p.Upn,
            ["email"] = p.Upn,
            ["iat"] = Epoch(now),
            ["exp"] = Epoch(now.AddMinutes(15)),
            ["auth_time"] = Epoch(now),
            ["amr"] = new[] { "pwd" },
            ["ver"] = "1.0",
        };
        if (pending.Nonce is { } nonce)
        {
            id["nonce"] = nonce;
        }

        return JsonSerializer.Serialize(new
        {
            access_token = AccessToken(p, issuedAt: now),
            token_type = "Bearer",
            expires_in = 900,
            refresh_token = Guid.NewGuid().ToString("N"),
            id_token = Sign("JWT", id),
            scope = "openid profile email offline_access office.read office.write",
        });
    }

    private void CheckClientAssertion(string? type, string? assertion)
    {
        if (type != "urn:ietf:params:oauth:client-assertion-type:jwt-bearer" || assertion is null)
        {
            throw new BadRequest("invalid_client");
        }

        var result = new JsonWebTokenHandler().ValidateTokenAsync(assertion, new TokenValidationParameters
        {
            ValidIssuer = ClientId,
            ValidAudience = Issuer,
            IssuerSigningKey = new RsaSecurityKey(ClientKey.ExportParameters(false)),
            ValidTypes = ["client-authentication+jwt"],
            ClockSkew = TimeSpan.FromSeconds(60),
        }).GetAwaiter().GetResult();
        if (!result.IsValid || !result.Claims.TryGetValue("sub", out var sub) || sub?.ToString() != ClientId)
        {
            throw new BadRequest("invalid_client");
        }
    }

    private string Sign(string typ, Dictionary<string, object> claims) => new JsonWebTokenHandler().CreateToken(new SecurityTokenDescriptor
    {
        Claims = claims,
        TokenType = typ,
        SigningCredentials = new SigningCredentials(new RsaSecurityKey(_signing) { KeyId = Kid }, SecurityAlgorithms.RsaSha256),
    });

    private static string Discovery() => JsonSerializer.Serialize(new Dictionary<string, object>
    {
        ["issuer"] = Issuer,
        ["authorization_endpoint"] = Issuer + "connect/authorize",
        ["token_endpoint"] = Issuer + "connect/token",
        ["end_session_endpoint"] = Issuer + "connect/logout",
        ["jwks_uri"] = Issuer + ".well-known/jwks.json",
        ["response_types_supported"] = new[] { "code" },
        ["subject_types_supported"] = new[] { "public" },
        ["id_token_signing_alg_values_supported"] = new[] { "RS256", "ES256" },
        ["code_challenge_methods_supported"] = new[] { "S256" },
        ["token_endpoint_auth_methods_supported"] = new[] { "private_key_jwt", "none" },
    });

    private string Jwks()
    {
        var rsa = _signing.ExportParameters(false);
        var ec = _ec.ExportParameters(false);
        return JsonSerializer.Serialize(new
        {
            keys = new object[]
            {
                new { kty = "RSA", use = "sig", alg = "RS256", kid = Kid, n = Base64UrlEncoder.Encode(rsa.Modulus!), e = Base64UrlEncoder.Encode(rsa.Exponent!) },
                new { kty = "EC", use = "sig", alg = "ES256", kid = EcKid, crv = "P-256", x = Base64UrlEncoder.Encode(ec.Q.X!), y = Base64UrlEncoder.Encode(ec.Q.Y!) },
            },
        });
    }

    private static long Epoch(DateTime t) => new DateTimeOffset(DateTime.SpecifyKind(t, DateTimeKind.Utc)).ToUnixTimeSeconds();

    /// <summary>A person of a tenant: a fresh opaque <c>sub</c> each time.</summary>
    public sealed record Person(string Sub, string Tenant, string Name, string Upn, string[] Licenses, string[] Roles)
    {
        /// <summary>BlueID session id.</summary>
        public string Sid { get; } = Guid.NewGuid().ToString("N");

        /// <summary>A member with a BlueOffice licence by default.</summary>
        public static Person Member(string tenant = TenantA, string[]? licenses = null, string[]? roles = null)
        {
            var sub = Guid.NewGuid().ToString();
            return new Person(sub, tenant, "Người dùng " + sub[..6], "u" + sub[..8] + "@acme.test", licenses ?? ["office.standard"], roles ?? []);
        }
    }

    private sealed class BadRequest(string error) : Exception(error);

    private sealed class FakeHandler(FakeBlueId id) : HttpMessageHandler
    {
        protected override async Task<HttpResponseMessage> SendAsync(HttpRequestMessage request, CancellationToken cancellationToken)
        {
            try
            {
                return request.RequestUri!.AbsolutePath switch
                {
                    "/.well-known/openid-configuration" or "/.well-known/oauth-authorization-server" => Json(Discovery()),
                    "/.well-known/jwks.json" => Json(id.Jwks()),
                    "/connect/token" when request.Method == HttpMethod.Post => Json(id.Token(
                        (await request.Content!.ReadAsStringAsync(cancellationToken)).Split('&').Select(p => p.Split('=', 2))
                            .ToDictionary(p => WebUtility.UrlDecode(p[0]), p => WebUtility.UrlDecode(p.Length > 1 ? p[1] : "")))),
                    var path when path.StartsWith("/directory/v1/users/", StringComparison.Ordinal) =>
                        id.Directory.Contains(WebUtility.UrlDecode(path["/directory/v1/users/".Length..]))
                            ? Json(JsonSerializer.Serialize(new { success = true, data = new { id = WebUtility.UrlDecode(path["/directory/v1/users/".Length..]) } }))
                            : new HttpResponseMessage(HttpStatusCode.NotFound),
                    _ => new HttpResponseMessage(HttpStatusCode.NotFound),
                };
            }
            catch (BadRequest e)
            {
                return new HttpResponseMessage(HttpStatusCode.BadRequest)
                {
                    Content = new StringContent(JsonSerializer.Serialize(new { error = e.Message }), Encoding.UTF8, "application/json"),
                };
            }
        }

        private static HttpResponseMessage Json(string body) => new(HttpStatusCode.OK) { Content = new StringContent(body, Encoding.UTF8, "application/json") };
    }
}
