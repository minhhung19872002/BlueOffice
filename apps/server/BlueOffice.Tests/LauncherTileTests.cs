using System.Net;
using System.Net.Http.Headers;
using System.Net.Http.Json;
using System.Text;
using System.Text.Json;
using Microsoft.AspNetCore.Mvc.Testing;
using Microsoft.Extensions.DependencyInjection;
using Microsoft.IdentityModel.JsonWebTokens;
using Xunit;

namespace BlueOffice.Tests;

/// <summary>
/// The organization's custom app tiles (BlueAdmin contract 2.5, P-OFFICE-14): BlueOffice trades the person's token for BlueAdmin's
/// <c>launcher.read</c> (BlueID contract 1.38 §3.5) and serves the tiles of their organization at <c>GET /api/launcher/tiles</c>;
/// guests and failures give no tiles, never an error.
/// </summary>
public sealed class LauncherTileTests : IDisposable
{
    private const string AdminUrl = "https://admin.blue.test";
    private readonly FakeBlueId _id = new();
    private readonly FakeBlueAdmin _admin = new();
    private readonly TestApp _app;

    public LauncherTileTests() => _app = App(configured: true);

    public void Dispose() => _app.Dispose();

    private TestApp App(bool configured) => new(
        blueId: _id,
        settings: configured
            ? new Dictionary<string, string?> { ["BlueAdmin:ApiUrl"] = AdminUrl, ["BlueAdmin:Resource"] = FakeBlueId.AdminResource }
            : null,
        services: s => s.AddHttpClient(BlueOffice.Api.BlueAdmin.LauncherTiles.HttpClient).ConfigurePrimaryHttpMessageHandler(() => _admin));

    private HttpClient Client(TestApp app, string? token)
    {
        var c = app.CreateClient(new WebApplicationFactoryClientOptions { BaseAddress = new Uri("https://localhost") });
        if (token is not null)
        {
            c.DefaultRequestHeaders.Authorization = new AuthenticationHeaderValue("Bearer", token);
        }

        return c;
    }

    private static async Task<string[]> NamesAsync(HttpClient c)
    {
        var r = await c.GetAsync(new Uri("/api/launcher/tiles", UriKind.Relative));
        Assert.Equal(HttpStatusCode.OK, r.StatusCode);
        var body = await r.Content.ReadFromJsonAsync<JsonElement>();
        return [.. body.GetProperty("items").EnumerateArray().Select(i => i.GetProperty("name").GetString()!)];
    }

    [Fact]
    public async Task MembersSeeTheTilesOfTheirOwnOrganization()
    {
        _admin.Tiles[FakeBlueId.TenantA] =
        [
            new { id = "t1", name = "Chấm công", url = "https://hr.acme.test", description = "Giờ làm", iconUrl = "https://hr.acme.test/i.png" },
            new { id = "t2", name = "Wiki", url = "https://wiki.acme.test", description = (string?)null, iconUrl = (string?)null },
            // Not https: left out rather than linked.
            new { id = "t3", name = "Cũ", url = "http://old.acme.test", description = (string?)null, iconUrl = (string?)null },
        ];
        _admin.Tiles[FakeBlueId.TenantB] = [new { id = "b1", name = "Khác", url = "https://b.test", description = (string?)null, iconUrl = (string?)null }];

        var alice = FakeBlueId.Person.Member();
        Assert.Equal(["Chấm công", "Wiki"], await NamesAsync(Client(_app, _id.AccessToken(alice))));
        Assert.Equal(["Khác"], await NamesAsync(Client(_app, _id.AccessToken(FakeBlueId.Person.Member(FakeBlueId.TenantB)))));

        // BlueAdmin saw launcher.read tokens of BlueAdmin, for each person's tenant.
        Assert.Equal(2, _admin.Calls);
        Assert.All(_admin.Tokens, t =>
        {
            Assert.Contains(FakeBlueId.AdminResource, t.Audiences);
            Assert.Equal("launcher.read", t.GetPayloadValue<string>("scp"));
        });

        // Kept for an hour: the second look does not ask BlueID or BlueAdmin again.
        var exchanges = _id.Exchanges;
        var full = await Client(_app, _id.AccessToken(alice)).GetFromJsonAsync<JsonElement>(new Uri("/api/launcher/tiles", UriKind.Relative));
        Assert.Equal(2, _admin.Calls);
        Assert.Equal(exchanges, _id.Exchanges);
        var first = full.GetProperty("items")[0];
        Assert.Equal("https://hr.acme.test", first.GetProperty("url").GetString());
        Assert.Equal("Giờ làm", first.GetProperty("description").GetString());
        Assert.Equal("https://hr.acme.test/i.png", first.GetProperty("iconUrl").GetString());
    }

    [Fact]
    public async Task GuestsAndFailuresGetNoTilesAndNoError()
    {
        _admin.Tiles[FakeBlueId.TenantA] = [new { id = "t1", name = "Wiki", url = "https://wiki.acme.test", description = (string?)null, iconUrl = (string?)null }];

        // A guest has no launcher.read (BlueID 1.38 §3.5): BlueAdmin is not asked.
        Assert.Empty(await NamesAsync(Client(_app, _id.AccessToken(FakeBlueId.Person.Member(), acct: "guest"))));
        Assert.Equal(0, _admin.Calls);

        // BlueAdmin down: no tiles, the page goes on.
        _admin.Down = true;
        Assert.Empty(await NamesAsync(Client(_app, _id.AccessToken(FakeBlueId.Person.Member()))));
        Assert.Equal(1, _admin.Calls);

        // Not signed in: the usual 401.
        Assert.Equal(HttpStatusCode.Unauthorized, (await Client(_app, null).GetAsync(new Uri("/api/launcher/tiles", UriKind.Relative))).StatusCode);

        // BlueAdmin not configured: no tiles, nothing asked.
        using var bare = App(configured: false);
        _admin.Down = false;
        Assert.Empty(await NamesAsync(Client(bare, _id.AccessToken(FakeBlueId.Person.Member()))));
        Assert.Equal(1, _admin.Calls);
    }

    /// <summary>BlueAdmin's <c>GET /api/launcher/tiles</c> (contract 2.5): tiles of the token's tid, launcher.read only.</summary>
    private sealed class FakeBlueAdmin : HttpMessageHandler
    {
        public Dictionary<string, object[]> Tiles { get; } = [];

        public List<JsonWebToken> Tokens { get; } = [];

        public int Calls;

        public bool Down { get; set; }

        protected override Task<HttpResponseMessage> SendAsync(HttpRequestMessage request, CancellationToken cancellationToken)
        {
            Interlocked.Increment(ref Calls);
            if (Down)
            {
                return Task.FromResult(new HttpResponseMessage(HttpStatusCode.ServiceUnavailable));
            }

            if (request.RequestUri!.AbsoluteUri != AdminUrl + "/api/launcher/tiles" || request.Headers.Authorization?.Scheme != "Bearer")
            {
                return Task.FromResult(new HttpResponseMessage(HttpStatusCode.Unauthorized));
            }

            var token = new JsonWebToken(request.Headers.Authorization.Parameter);
            lock (Tokens)
            {
                Tokens.Add(token);
            }

            if (!token.Audiences.Contains(FakeBlueId.AdminResource) || token.GetPayloadValue<string>("scp") != "launcher.read")
            {
                return Task.FromResult(new HttpResponseMessage(HttpStatusCode.Forbidden));
            }

            var items = Tiles.GetValueOrDefault(token.GetPayloadValue<string>("tid")) ?? [];
            var res = new HttpResponseMessage(HttpStatusCode.OK)
            {
                Content = new StringContent(JsonSerializer.Serialize(new { items }), Encoding.UTF8, "application/json"),
            };
            res.Headers.CacheControl = new CacheControlHeaderValue { Private = true, MaxAge = TimeSpan.FromHours(1) };
            return Task.FromResult(res);
        }
    }
}
