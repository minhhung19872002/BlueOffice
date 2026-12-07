using System.Net;
using System.Security.Cryptography;
using System.Text;
using BlueOffice.Domain;
using BlueOffice.Infrastructure.Hosts;
using Microsoft.Extensions.Logging.Abstractions;
using Microsoft.IdentityModel.JsonWebTokens;
using Microsoft.IdentityModel.Tokens;
using Xunit;

namespace BlueOffice.Tests;

/// <summary>A host signing its WOPI access tokens with ES256 (BlueMail), RFC 7518 §3.4 / RFC 7517 EC keys.</summary>
public sealed class HostTokenEs256Tests
{
    [Fact]
    public async Task AnEs256HostTokenIsAccepted()
    {
        using var ec = ECDsa.Create(ECCurve.NamedCurves.nistP256);
        var p = ec.ExportParameters(false);
        var jwks = $$"""{"keys":[{"kty":"EC","use":"sig","alg":"ES256","kid":"m1","crv":"P-256","x":"{{Base64UrlEncoder.Encode(p.Q.X!)}}","y":"{{Base64UrlEncoder.Encode(p.Q.Y!)}}"}]}""";
        var host = new HostConfig { Name = "bluemail", Protocol = HostProtocol.Wopi, JwksUrl = "http://mail/jwks", Issuer = "http://mail", TenantFromToken = true };
        var token = new JsonWebTokenHandler().CreateToken(new SecurityTokenDescriptor
        {
            Issuer = "http://mail",
            Audience = "blueoffice",
            Expires = DateTime.UtcNow.AddHours(1),
            Claims = new Dictionary<string, object> { ["sub"] = "u1", ["name"] = "Ngô An", ["tid"] = "t1", ["fid"] = "a1" },
            SigningCredentials = new SigningCredentials(new ECDsaSecurityKey(ec) { KeyId = "m1" }, SecurityAlgorithms.EcdsaSha256),
        });

        var validator = new HostTokenValidator(new JwksFactory(jwks), TimeProvider.System, NullLogger<HostTokenValidator>.Instance);
        var claims = await validator.ValidateAsync(host, token, CancellationToken.None);
        Assert.Equal("u1", claims.Subject);
        Assert.Equal("a1", claims.FileId);
        Assert.Equal("t1", claims.Identity.FindFirst("tid")?.Value);
    }

    private sealed class JwksFactory(string json) : IHttpClientFactory
    {
        public HttpClient CreateClient(string name) => new(new Handler(json));

        private sealed class Handler(string json) : HttpMessageHandler
        {
            protected override Task<HttpResponseMessage> SendAsync(HttpRequestMessage request, CancellationToken cancellationToken) =>
                Task.FromResult(new HttpResponseMessage(HttpStatusCode.OK) { Content = new StringContent(json, Encoding.UTF8, "application/json") });
        }
    }
}
