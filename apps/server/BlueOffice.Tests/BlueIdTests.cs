using System.Net;
using System.Net.Http.Headers;
using System.Net.Http.Json;
using System.Text;
using System.Text.Json;
using BlueOffice.Infrastructure.Data;
using Microsoft.AspNetCore.Mvc.Testing;
using Microsoft.EntityFrameworkCore;
using Microsoft.Extensions.DependencyInjection;
using Xunit;

namespace BlueOffice.Tests;

/// <summary>BlueID integration (contract 1.26): tokens, licence, tenants, events, back-channel logout, BFF sign-in.</summary>
public sealed class BlueIdTests : IDisposable
{
    private readonly FakeBlueId _id = new();
    private readonly TestApp _app;

    public BlueIdTests() => _app = new TestApp(blueId: _id);

    public void Dispose() => _app.Dispose();

    private HttpClient Bearer(string token)
    {
        var c = _app.CreateClient(new WebApplicationFactoryClientOptions { BaseAddress = new Uri("https://localhost") });
        c.DefaultRequestHeaders.Authorization = new AuthenticationHeaderValue("Bearer", token);
        return c;
    }

    private static async Task<string?> ErrorCode(HttpResponseMessage r)
    {
        var body = await r.Content.ReadAsStringAsync();
        if (body.Length == 0)
        {
            return null;
        }

        using var doc = JsonDocument.Parse(body);
        return doc.RootElement.TryGetProperty("errors", out var e) && e.GetArrayLength() > 0 ? e[0].GetProperty("code").GetString() : null;
    }

    [Fact]
    public async Task AnAccessTokenOfBlueIdSignsInAndBindsTheTenant()
    {
        var alice = FakeBlueId.Person.Member();
        var r = await Bearer(_id.AccessToken(alice)).GetAsync(new Uri("/api/me", UriKind.Relative));
        Assert.Equal(HttpStatusCode.OK, r.StatusCode);

        using var scope = _app.Services.CreateScope();
        var db = scope.ServiceProvider.GetRequiredService<BlueOfficeDbContext>();
        var user = await db.Users.SingleAsync(u => u.Subject == alice.Sub);
        Assert.Equal(FakeBlueId.TenantA, user.TenantId);
        Assert.Equal(alice.Name, user.DisplayName);
    }

    [Fact]
    public async Task TokensForAnotherResourceOrWithoutLicenceAreRefused()
    {
        var alice = FakeBlueId.Person.Member();
        var wrongAudience = await Bearer(_id.AccessToken(alice, audience: "https://api.drive.blue.test")).GetAsync(new Uri("/api/me", UriKind.Relative));
        Assert.Equal(HttpStatusCode.Unauthorized, wrongAudience.StatusCode);

        var bob = FakeBlueId.Person.Member(licenses: ["drive.standard"]);
        var noLicence = await Bearer(_id.AccessToken(bob)).GetAsync(new Uri("/api/me", UriKind.Relative));
        Assert.Equal(HttpStatusCode.Forbidden, noLicence.StatusCode);
        Assert.Equal("license_required", await ErrorCode(noLicence));

        // The admin centre's token (office.admin, contract 1.23 §3.5) is for /blueadmin only.
        var admin = FakeBlueId.Person.Member(roles: ["Office.Admin"]);
        var adminToken = await Bearer(_id.AccessToken(admin, scope: "office.admin")).GetAsync(new Uri("/api/me", UriKind.Relative));
        Assert.Equal(HttpStatusCode.Forbidden, adminToken.StatusCode);
    }

    [Fact]
    public async Task TenantsDoNotSeeEachOthersDocuments()
    {
        var alice = FakeBlueId.Person.Member(FakeBlueId.TenantA);
        var carol = FakeBlueId.Person.Member(FakeBlueId.TenantB);
        var a = Bearer(_id.AccessToken(alice));
        var c = Bearer(_id.AccessToken(carol));

        using var content = new ByteArrayContent(Encoding.UTF8.GetBytes("hello"));
        var created = await a.PostAsync(new Uri("/api/files?name=a.txt", UriKind.Relative), content);
        Assert.Equal(HttpStatusCode.Created, created.StatusCode);
        var id = (await created.Content.ReadFromJsonAsync<JsonElement>()).GetProperty("id").GetString();

        Assert.Equal(HttpStatusCode.OK, (await a.GetAsync(new Uri($"/api/files/{id}", UriKind.Relative))).StatusCode);
        Assert.Equal(HttpStatusCode.NotFound, (await c.GetAsync(new Uri($"/api/files/{id}", UriKind.Relative))).StatusCode);

        // The same opaque subject in two tenants is two people.
        var twin = alice with { Tenant = FakeBlueId.TenantB };
        Assert.Equal(HttpStatusCode.OK, (await Bearer(_id.AccessToken(twin)).GetAsync(new Uri("/api/me", UriKind.Relative))).StatusCode);
        using var scope = _app.Services.CreateScope();
        Assert.Equal(2, await scope.ServiceProvider.GetRequiredService<BlueOfficeDbContext>().Users.CountAsync(u => u.Subject == alice.Sub));
    }

    [Fact]
    public async Task EditorSessionsAndCoAuthoringWriteInTheirTenant()
    {
        var alice = FakeBlueId.Person.Member(FakeBlueId.TenantA);
        var carol = FakeBlueId.Person.Member(FakeBlueId.TenantB);
        var a = Bearer(_id.AccessToken(alice));
        using var content = new ByteArrayContent("v1"u8.ToArray());
        var created = await a.PostAsync(new Uri("/api/files?name=a.docx", UriKind.Relative), content);
        var fileId = (await created.Content.ReadFromJsonAsync<JsonElement>()).GetProperty("id").GetString();
        var res = await a.PostAsJsonAsync(new Uri("/api/sessions", UriKind.Relative), new { fileId });
        Assert.Equal(HttpStatusCode.Created, res.StatusCode);
        var session = await res.Content.ReadFromJsonAsync<JsonElement>();
        var sid = session.GetProperty("sessionId").GetString();
        var secret = session.GetProperty("sessionToken").GetString();

        // The session's own token works without a BlueID token, in the session's tenant.
        using var anon = _app.CreateClient(new WebApplicationFactoryClientOptions { BaseAddress = new Uri("https://localhost") });
        anon.DefaultRequestHeaders.Add("X-Session-Token", secret);
        Assert.Equal("v1"u8.ToArray(), await anon.GetByteArrayAsync(new Uri($"/api/sessions/{sid}/contents", UriKind.Relative)));

        // A person of another organization cannot use it, even with the secret.
        var c = Bearer(_id.AccessToken(carol));
        c.DefaultRequestHeaders.Add("X-Session-Token", secret);
        Assert.Equal(HttpStatusCode.Forbidden, (await c.GetAsync(new Uri($"/api/sessions/{sid}", UriKind.Relative))).StatusCode);

        await using (var ws = await _app.ConnectAsync($"{session.GetProperty("collab").GetProperty("url").GetString()}&token={secret}"))
        {
            await ws.WaitEventAsync("welcome");
        }

        using var scope = _app.Services.CreateScope();
        var db = scope.ServiceProvider.GetRequiredService<BlueOfficeDbContext>();
        var room = await db.CollabSessions.SingleAsync();
        Assert.Equal(FakeBlueId.TenantA, room.TenantId);
        Assert.StartsWith($"local@{FakeBlueId.TenantA}/", room.RoomKey, StringComparison.Ordinal);
        Assert.All(await db.AuditEntries.ToListAsync(), e => Assert.Equal(FakeBlueId.TenantA, e.TenantId));
    }

    private async Task<HttpResponseMessage> PushAsync(string set)
    {
        using var client = _app.CreateClient(new WebApplicationFactoryClientOptions { BaseAddress = new Uri("https://localhost") });
        using var body = new StringContent(set, Encoding.UTF8);
        body.Headers.ContentType = new MediaTypeHeaderValue("application/secevent+jwt");
        return await client.PostAsync(new Uri("/blueid/events", UriKind.Relative), body);
    }

    [Fact]
    public async Task ADisabledUserIsRefusedWithInsufficientClaims()
    {
        var alice = FakeBlueId.Person.Member();
        var token = _id.AccessToken(alice, issuedAt: DateTime.UtcNow.AddSeconds(-30));
        Assert.Equal(HttpStatusCode.OK, (await Bearer(token).GetAsync(new Uri("/api/me", UriKind.Relative))).StatusCode);

        var pushed = await PushAsync(_id.SecurityEvent("user.disabled", "user", alice.Sub, 1, alice.Tenant, new Dictionary<string, object> { ["reason"] = "admin_action" }));
        Assert.Equal(HttpStatusCode.Accepted, pushed.StatusCode);

        var refused = await Bearer(token).GetAsync(new Uri("/api/me", UriKind.Relative));
        Assert.Equal(HttpStatusCode.Unauthorized, refused.StatusCode);
        Assert.Contains("insufficient_claims", refused.Headers.WwwAuthenticate.ToString(), StringComparison.Ordinal);
    }

    [Fact]
    public async Task ADeletedTenantIsPurged()
    {
        var alice = FakeBlueId.Person.Member(FakeBlueId.TenantB);
        var a = Bearer(_id.AccessToken(alice));
        using var content = new ByteArrayContent(Encoding.UTF8.GetBytes("bye"));
        Assert.Equal(HttpStatusCode.Created, (await a.PostAsync(new Uri("/api/files?name=b.txt", UriKind.Relative), content)).StatusCode);
        var keep = FakeBlueId.Person.Member(FakeBlueId.TenantA);
        Assert.Equal(HttpStatusCode.OK, (await Bearer(_id.AccessToken(keep)).GetAsync(new Uri("/api/me", UriKind.Relative))).StatusCode);

        var pushed = await PushAsync(_id.SecurityEvent("tenant.deleted", "tenant", FakeBlueId.TenantB, 1, FakeBlueId.TenantB, new Dictionary<string, object> { ["deletedAt"] = DateTimeOffset.UtcNow.ToString("O") }));
        Assert.Equal(HttpStatusCode.Accepted, pushed.StatusCode);

        using var scope = _app.Services.CreateScope();
        var db = scope.ServiceProvider.GetRequiredService<BlueOfficeDbContext>();
        Assert.Equal(0, await db.Files.CountAsync(f => f.TenantId == FakeBlueId.TenantB));
        Assert.Equal(0, await db.Users.CountAsync(u => u.TenantId == FakeBlueId.TenantB));
        Assert.Equal(1, await db.Users.CountAsync(u => u.TenantId == FakeBlueId.TenantA));
    }

    [Fact]
    public async Task BackchannelLogoutChecksTheTokenAndEndsTheSession()
    {
        var alice = FakeBlueId.Person.Member();
        var token = _id.AccessToken(alice, issuedAt: DateTime.UtcNow.AddSeconds(-5));
        using var client = _app.CreateClient(new WebApplicationFactoryClientOptions { BaseAddress = new Uri("https://localhost") });

        using var withNonce = new FormUrlEncodedContent([new("logout_token", _id.LogoutToken(alice, withNonce: true))]);
        Assert.Equal(HttpStatusCode.BadRequest, (await client.PostAsync(new Uri("/blueid/backchannel-logout", UriKind.Relative), withNonce)).StatusCode);

        using var good = new FormUrlEncodedContent([new("logout_token", _id.LogoutToken(alice))]);
        Assert.Equal(HttpStatusCode.OK, (await client.PostAsync(new Uri("/blueid/backchannel-logout", UriKind.Relative), good)).StatusCode);
        Assert.Equal(HttpStatusCode.Unauthorized, (await Bearer(token).GetAsync(new Uri("/api/me", UriKind.Relative))).StatusCode);
    }

    [Fact]
    public async Task TenantStatusAnswersBlueIdOnly()
    {
        var alice = FakeBlueId.Person.Member();
        Assert.Equal(HttpStatusCode.OK, (await Bearer(_id.AccessToken(alice)).GetAsync(new Uri("/api/me", UriKind.Relative))).StatusCode);
        using var client = _app.CreateClient(new WebApplicationFactoryClientOptions { BaseAddress = new Uri("https://localhost") });

        using var ask = new HttpRequestMessage(HttpMethod.Get, $"/blueid/tenants/{FakeBlueId.TenantA}/status");
        ask.Headers.Authorization = new AuthenticationHeaderValue("Bearer", _id.StatusToken(FakeBlueId.TenantA));
        var r = await client.SendAsync(ask);
        Assert.Equal(HttpStatusCode.OK, r.StatusCode);
        var status = await r.Content.ReadFromJsonAsync<JsonElement>();
        Assert.True(status.GetProperty("provisioned").GetBoolean());
        Assert.Equal(1, status.GetProperty("activeUsers").GetInt64());

        using var wrong = new HttpRequestMessage(HttpMethod.Get, $"/blueid/tenants/{FakeBlueId.TenantB}/status");
        wrong.Headers.Authorization = new AuthenticationHeaderValue("Bearer", _id.StatusToken(FakeBlueId.TenantA));
        Assert.Equal(HttpStatusCode.Unauthorized, (await client.SendAsync(wrong)).StatusCode);
    }

    [Fact]
    public async Task WebSignInGoesThroughBlueIdAndKeepsTokensOnTheServer()
    {
        var alice = FakeBlueId.Person.Member();
        using var browser = _app.CreateClient(new WebApplicationFactoryClientOptions { BaseAddress = new Uri("https://localhost"), AllowAutoRedirect = false, HandleCookies = true });

        var start = await browser.GetAsync(new Uri("/api/auth/signin?returnUrl=/doc", UriKind.Relative));
        Assert.Equal(HttpStatusCode.Redirect, start.StatusCode);
        var authorize = start.Headers.Location!;
        Assert.StartsWith(FakeBlueId.Issuer + "connect/authorize", authorize.ToString(), StringComparison.Ordinal);
        var q = System.Web.HttpUtility.ParseQueryString(authorize.Query);
        Assert.Contains("office.write", q["scope"], StringComparison.Ordinal);
        Assert.Contains("cp1", q["claims"], StringComparison.Ordinal);

        var code = _id.Authorize(authorize, alice);
        var callback = await browser.GetAsync(new Uri($"/signin-oidc?code={code}&state={Uri.EscapeDataString(q["state"]!)}", UriKind.Relative));
        Assert.Equal(HttpStatusCode.Redirect, callback.StatusCode);
        Assert.Equal("/doc", callback.Headers.Location!.ToString());

        var session = await browser.GetFromJsonAsync<JsonElement>(new Uri("/api/auth/session", UriKind.Relative));
        Assert.True(session.GetProperty("signedIn").GetBoolean());
        Assert.Equal(FakeBlueId.TenantA, session.GetProperty("tid").GetString());
        Assert.Equal(HttpStatusCode.OK, (await browser.GetAsync(new Uri("/api/me", UriKind.Relative))).StatusCode);

        // A cookie write needs the anti-CSRF header.
        using var noHeader = new StringContent("{\"name\":\"x\"}", Encoding.UTF8, "application/json");
        Assert.Equal(HttpStatusCode.Forbidden, (await browser.PostAsync(new Uri("/api/folders", UriKind.Relative), noHeader)).StatusCode);
        using var withHeader = new HttpRequestMessage(HttpMethod.Post, "/api/folders") { Content = new StringContent("{\"name\":\"x\"}", Encoding.UTF8, "application/json") };
        withHeader.Headers.Add("X-BlueOffice-Csrf", "1");
        Assert.True((await browser.SendAsync(withHeader)).IsSuccessStatusCode);

        // The web app signs out with fetch: BlueID's end-session URL comes back as JSON, with the ID token as hint.
        using (var signout = new HttpRequestMessage(HttpMethod.Post, "/api/auth/signout"))
        {
            signout.Headers.Add("X-BlueOffice-Csrf", "1");
            signout.Headers.Accept.ParseAdd("application/json");
            var r = await browser.SendAsync(signout);
            Assert.Equal(HttpStatusCode.OK, r.StatusCode);
            var url = (await r.Content.ReadFromJsonAsync<JsonElement>()).GetProperty("url").GetString()!;
            Assert.StartsWith(FakeBlueId.Issuer + "connect/logout?", url, StringComparison.Ordinal);
            Assert.Contains("id_token_hint=", url, StringComparison.Ordinal);
            Assert.Equal(HttpStatusCode.Unauthorized, (await browser.GetAsync(new Uri("/api/me", UriKind.Relative))).StatusCode);
        }

        // Back-channel logout ends the cookie session too.
        var again = (await browser.GetAsync(new Uri("/api/auth/signin?returnUrl=/doc", UriKind.Relative))).Headers.Location!;
        var q2 = System.Web.HttpUtility.ParseQueryString(again.Query);
        await browser.GetAsync(new Uri($"/signin-oidc?code={_id.Authorize(again, alice)}&state={Uri.EscapeDataString(q2["state"]!)}", UriKind.Relative));
        Assert.Equal(HttpStatusCode.OK, (await browser.GetAsync(new Uri("/api/me", UriKind.Relative))).StatusCode);
        using var plain = _app.CreateClient(new WebApplicationFactoryClientOptions { BaseAddress = new Uri("https://localhost") });
        using var logout = new FormUrlEncodedContent([new("logout_token", _id.LogoutToken(alice))]);
        Assert.Equal(HttpStatusCode.OK, (await plain.PostAsync(new Uri("/blueid/backchannel-logout", UriKind.Relative), logout)).StatusCode);
        Assert.Equal(HttpStatusCode.Unauthorized, (await browser.GetAsync(new Uri("/api/me", UriKind.Relative))).StatusCode);
    }
}
