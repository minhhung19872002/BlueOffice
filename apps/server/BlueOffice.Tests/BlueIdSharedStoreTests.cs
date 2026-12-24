using System.Net;
using System.Net.Http.Headers;
using System.Text;
using BlueID.AspNetCore;
using Microsoft.AspNetCore.Mvc.Testing;
using Microsoft.Extensions.DependencyInjection;
using Microsoft.IdentityModel.JsonWebTokens;
using Npgsql;
using Testcontainers.Redis;
using Xunit;
using Xunit.Abstractions;

namespace BlueOffice.Tests;

/// <summary>
/// Two api instances behind one load balancer (BlueId:SharedStore, BlueID docs/11 "Nhiều máy chủ"): an event or a back-channel
/// logout reaches one of them, and both refuse the same tokens and skip the events the other one handled.
/// </summary>
public sealed class BlueIdSharedStoreTests(ITestOutputHelper output)
{
    private readonly FakeBlueId _id = new();

    private static HttpClient Client(TestApp app, string? bearer = null)
    {
        var c = app.CreateClient(new WebApplicationFactoryClientOptions { BaseAddress = new Uri("https://localhost") });
        if (bearer is not null)
        {
            c.DefaultRequestHeaders.Authorization = new AuthenticationHeaderValue("Bearer", bearer);
        }

        return c;
    }

    private static async Task<HttpStatusCode> MeAsync(TestApp app, string token)
    {
        using var c = Client(app, token);
        using var r = await c.GetAsync(new Uri("/api/me", UriKind.Relative));
        return r.StatusCode;
    }

    private static async Task<HttpStatusCode> PushAsync(TestApp app, string set)
    {
        using var c = Client(app);
        using var body = new StringContent(set, Encoding.UTF8);
        body.Headers.ContentType = new MediaTypeHeaderValue("application/secevent+jwt");
        using var r = await c.PostAsync(new Uri("/blueid/events", UriKind.Relative), body);
        return r.StatusCode;
    }

    /// <summary>Runs the scenario on two instances over <paramref name="settings"/> and <paramref name="dataDir"/>.</summary>
    private async Task TwoInstancesShareAsync(Dictionary<string, string?> settings, string dataDir)
    {
        using var a = new TestApp(blueId: _id, settings: settings, dataDir: dataDir);
        // The first instance creates the database before the second one starts.
        Client(a).Dispose();
        using var b = new TestApp(blueId: _id, settings: settings, dataDir: dataDir);

        // A disabled user: the event reaches instance A; B refuses the token too.
        var alice = FakeBlueId.Person.Member(FakeBlueId.TenantA);
        var aliceToken = _id.AccessToken(alice, issuedAt: DateTime.UtcNow.AddSeconds(-30));
        Assert.Equal(HttpStatusCode.OK, await MeAsync(a, aliceToken));
        Assert.Equal(HttpStatusCode.OK, await MeAsync(b, aliceToken));
        var disabled = _id.SecurityEvent("user.disabled", "user", alice.Sub, 1, alice.Tenant, new Dictionary<string, object> { ["reason"] = "admin_action" });
        Assert.Equal(HttpStatusCode.Accepted, await PushAsync(a, disabled));
        Assert.Equal(HttpStatusCode.Unauthorized, await MeAsync(b, aliceToken));
        Assert.Equal(HttpStatusCode.Unauthorized, await MeAsync(a, aliceToken));
        // A token issued after the event (signed in again, re-enabled) is accepted on both.
        var fresh = _id.AccessToken(alice, issuedAt: DateTime.UtcNow.AddSeconds(2));
        Assert.Equal(HttpStatusCode.OK, await MeAsync(b, fresh));

        // B knows the event as handled (same jti, same subject order): BlueID's retry to B is not handled again.
        var jti = new JsonWebToken(disabled).Id;
        Assert.True(await b.Services.GetRequiredService<IBlueIdEventStore>().SeenAsync(jti, CancellationToken.None));
        Assert.Equal(1, await b.Services.GetRequiredService<IBlueIdEventStore>().LastSeqAsync("user", alice.Sub, CancellationToken.None));
        Assert.Equal(HttpStatusCode.Accepted, await PushAsync(b, disabled));

        // Back-channel logout at B ends the session's tokens at A.
        var bob = FakeBlueId.Person.Member(FakeBlueId.TenantA);
        var bobToken = _id.AccessToken(bob, issuedAt: DateTime.UtcNow.AddSeconds(-5));
        Assert.Equal(HttpStatusCode.OK, await MeAsync(a, bobToken));
        using (var c = Client(b))
        {
            using var form = new FormUrlEncodedContent([new("logout_token", _id.LogoutToken(bob))]);
            using var r = await c.PostAsync(new Uri("/blueid/backchannel-logout", UriKind.Relative), form);
            Assert.Equal(HttpStatusCode.OK, r.StatusCode);
        }

        Assert.Equal(HttpStatusCode.Unauthorized, await MeAsync(a, bobToken));

        // A suspended tenant (event at A) is refused at B until resumed (event at B).
        var carol = FakeBlueId.Person.Member(FakeBlueId.TenantB);
        var carolToken = _id.AccessToken(carol);
        Assert.Equal(HttpStatusCode.OK, await MeAsync(b, carolToken));
        Assert.Equal(HttpStatusCode.Accepted, await PushAsync(a, _id.SecurityEvent("tenant.suspended", "tenant", FakeBlueId.TenantB, 1, FakeBlueId.TenantB)));
        Assert.Equal(HttpStatusCode.Unauthorized, await MeAsync(b, carolToken));
        Assert.Equal(HttpStatusCode.Accepted, await PushAsync(b, _id.SecurityEvent("tenant.resumed", "tenant", FakeBlueId.TenantB, 2, FakeBlueId.TenantB)));
        Assert.Equal(HttpStatusCode.OK, await MeAsync(a, carolToken));
        // An older event of the subject (seq 1 again, new jti) is dropped by the other instance: the tenant stays resumed.
        Assert.Equal(HttpStatusCode.Accepted, await PushAsync(a, _id.SecurityEvent("tenant.suspended", "tenant", FakeBlueId.TenantB, 1, FakeBlueId.TenantB)));
        Assert.Equal(HttpStatusCode.OK, await MeAsync(b, carolToken));
    }

    private static string TempDir() => Directory.CreateTempSubdirectory("bo-blueid-shared-").FullName;

    private static void Delete(string dir)
    {
        try
        {
            Directory.Delete(dir, recursive: true);
        }
        catch (IOException)
        {
            // Best effort (SQLite may still hold the file a moment).
        }
    }

    [Fact]
    public async Task TwoInstancesShareRevocationsAndEventsThroughTheDatabase()
    {
        var dir = TempDir();
        try
        {
            await TwoInstancesShareAsync(new Dictionary<string, string?> { ["BlueId:SharedStore"] = "Database" }, dir);
        }
        finally
        {
            Delete(dir);
        }
    }

    /// <summary>The same on PostgreSQL (the store of the multi-instance compose file) when <c>BO_TEST_POSTGRES</c> holds a
    /// connection string of a role that may create databases; without it the test does nothing (as <c>MigrationTests</c>).</summary>
    [Fact]
    public async Task TwoInstancesShareRevocationsAndEventsThroughPostgresWhenConfigured()
    {
        var admin = Environment.GetEnvironmentVariable("BO_TEST_POSTGRES");
        if (string.IsNullOrEmpty(admin))
        {
            return;
        }

        var name = $"bo_blueid_{Guid.NewGuid():N}";
        await using (var c = new NpgsqlConnection(admin))
        {
            await c.OpenAsync();
            await using var cmd = new NpgsqlCommand($"CREATE DATABASE \"{name}\"", c);
            await cmd.ExecuteNonQueryAsync();
        }

        var dir = TempDir();
        try
        {
            await TwoInstancesShareAsync(
                new Dictionary<string, string?>
                {
                    ["BlueId:SharedStore"] = "Database",
                    ["Database:Provider"] = "Postgres",
                    ["ConnectionStrings:Default"] = new NpgsqlConnectionStringBuilder(admin) { Database = name, Pooling = false }.ConnectionString,
                },
                dir);
        }
        finally
        {
            Delete(dir);
            await using var c = new NpgsqlConnection(admin);
            await c.OpenAsync();
            await using var cmd = new NpgsqlCommand($"DROP DATABASE IF EXISTS \"{name}\" WITH (FORCE)", c);
            await cmd.ExecuteNonQueryAsync();
        }
    }

    /// <summary>A session cookie lives for days: a disabled person's stays refused after the access tokens have expired and
    /// after a restart (BlueID BUG-177, contract §7.5), with the default settings.</summary>
    [Fact]
    public async Task ADisabledPersonsCookieStaysRefusedForItsWholeLife()
    {
        var dir = TempDir();
        try
        {
            var keys = new Dictionary<string, string?> { ["DataProtection:KeysPath"] = Path.Combine(dir, "keys") };
            var clock = new TestClock();
            string alice, bob;
            using (var app = new TestApp(blueId: _id, settings: keys, clock: clock, dataDir: dir))
            {
                var person = FakeBlueId.Person.Member();
                alice = await SignInAsync(app, person);
                bob = await SignInAsync(app, FakeBlueId.Person.Member());
                Assert.Equal(HttpStatusCode.OK, await CookieAsync(app, alice));
                Assert.Equal(HttpStatusCode.Accepted, await PushAsync(app, _id.SecurityEvent("user.disabled", "user", person.Sub, 1, person.Tenant)));
                Assert.Equal(HttpStatusCode.Unauthorized, await CookieAsync(app, alice));

                clock.Advance(TimeSpan.FromHours(2));
                // Another revocation trims what has expired.
                var carol = FakeBlueId.Person.Member();
                Assert.Equal(HttpStatusCode.Accepted, await PushAsync(app, _id.SecurityEvent("user.disabled", "user", carol.Sub, 1, carol.Tenant)));
                Assert.Equal(HttpStatusCode.Unauthorized, await CookieAsync(app, alice));
                Assert.Equal(HttpStatusCode.OK, await CookieAsync(app, bob));
            }

            clock.Advance(TimeSpan.FromDays(12));
            using var restarted = new TestApp(blueId: _id, settings: keys, clock: clock, dataDir: dir);
            Assert.Equal(HttpStatusCode.Unauthorized, await CookieAsync(restarted, alice));
            Assert.Equal(HttpStatusCode.OK, await CookieAsync(restarted, bob));
            Assert.True(BlueOffice.Api.Auth.BlueIdSetup.RevocationRetention > BlueOffice.Api.Auth.BlueIdSetup.SessionLifetime);
        }
        finally
        {
            Delete(dir);
        }
    }

    /// <summary>Signs in on the web and returns the session cookie, as somebody who kept a copy would send it.</summary>
    private async Task<string> SignInAsync(TestApp app, FakeBlueId.Person person)
    {
        using var browser = app.CreateClient(new WebApplicationFactoryClientOptions { BaseAddress = new Uri("https://localhost"), AllowAutoRedirect = false });
        using var start = await browser.GetAsync(new Uri("/api/auth/signin?returnUrl=/doc", UriKind.Relative));
        var authorize = start.Headers.Location!;
        var state = System.Web.HttpUtility.ParseQueryString(authorize.Query)["state"]!;
        using var callback = await browser.GetAsync(new Uri($"/signin-oidc?code={_id.Authorize(authorize, person)}&state={Uri.EscapeDataString(state)}", UriKind.Relative));
        return string.Join("; ", callback.Headers.GetValues("Set-Cookie").Select(c => c.Split(';')[0]).Where(c => c.StartsWith("__Host-bo_session", StringComparison.Ordinal)));
    }

    private static async Task<HttpStatusCode> CookieAsync(TestApp app, string cookie)
    {
        using var c = app.CreateClient(new WebApplicationFactoryClientOptions { BaseAddress = new Uri("https://localhost"), HandleCookies = false });
        c.DefaultRequestHeaders.Add("Cookie", cookie);
        using var r = await c.GetAsync(new Uri("/api/me", UriKind.Relative));
        return r.StatusCode;
    }

    [Fact]
    public async Task WithoutASharedStoreTheOtherInstanceDoesNotKnow()
    {
        // The reason for BlueId:SharedStore: memory of one process only.
        var dir = TempDir();
        try
        {
            var memory = new Dictionary<string, string?> { ["BlueId:SharedStore"] = "Memory" };
            using var a = new TestApp(blueId: _id, settings: memory, dataDir: dir);
            Client(a).Dispose();
            using var b = new TestApp(blueId: _id, settings: memory, dataDir: dir);
            var alice = FakeBlueId.Person.Member();
            var token = _id.AccessToken(alice, issuedAt: DateTime.UtcNow.AddSeconds(-30));
            Assert.Equal(HttpStatusCode.Accepted, await PushAsync(a, _id.SecurityEvent("user.disabled", "user", alice.Sub, 1, alice.Tenant)));
            Assert.Equal(HttpStatusCode.Unauthorized, await MeAsync(a, token));
            Assert.Equal(HttpStatusCode.OK, await MeAsync(b, token));
        }
        finally
        {
            Delete(dir);
        }
    }

    [DockerFact]
    public async Task TwoInstancesShareRevocationsAndEventsThroughRedis()
    {
        RedisContainer container;
        try
        {
            container = new RedisBuilder("redis:7-alpine").Build();
            await container.StartAsync();
        }
        catch (Exception e) when (e is not OutOfMemoryException)
        {
            output.WriteLine($"Skipped: Docker/Redis unavailable ({e.GetType().Name}: {e.Message})");
            return;
        }

        var dir = TempDir();
        try
        {
            await TwoInstancesShareAsync(
                new Dictionary<string, string?>
                {
                    ["BlueId:SharedStore"] = "Redis",
                    ["ConnectionStrings:Redis"] = container.GetConnectionString(),
                },
                dir);
        }
        finally
        {
            await container.DisposeAsync();
            Delete(dir);
        }
    }

    [Fact]
    public void AnUnknownStoreIsAConfigurationError()
    {
        var services = new ServiceCollection();
        Assert.Throws<InvalidOperationException>(() => BlueOffice.Api.Auth.BlueIdSharedStores.AddBlueIdSharedStores(services, "Cassandra", null));
    }
}
