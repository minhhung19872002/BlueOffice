using System.Net.Http.Headers;
using System.Security.Claims;
using System.Text.Json;
using BlueID.AspNetCore;
using Microsoft.AspNetCore.Authentication;
using Microsoft.Extensions.Caching.Memory;

namespace BlueOffice.Api.BlueAdmin;

/// <summary>A custom app tile of the organization (BlueAdmin contract 2.5).</summary>
/// <param name="Id">Tile id.</param>
/// <param name="Name">Name shown.</param>
/// <param name="Url">Where it opens (https).</param>
/// <param name="Description">Optional description.</param>
/// <param name="IconUrl">Optional icon (https).</param>
public sealed record LauncherTile(string Id, string Name, string Url, string? Description, string? IconUrl);

/// <summary>
/// The organization's custom app tiles for the app launcher (BlueAdmin contract 2.5, BlueID contract 1.38 §3.5): BlueOffice trades the
/// person's token for BlueAdmin's <c>launcher.read</c> (Token Exchange with its own confidential application) and reads
/// <c>GET {BlueAdmin}/api/launcher/tiles</c>. Kept up to an hour per person; anything that goes wrong (BlueAdmin down, a guest, an
/// expired session) gives no tiles and never blocks the page.
/// </summary>
public sealed class LauncherTiles(
    IServiceProvider services,
    IHttpClientFactory http,
    IMemoryCache cache,
    BlueAdminOptions options,
    ILogger<LauncherTiles> log)
{
    /// <summary>Named HTTP client for BlueAdmin.</summary>
    public const string HttpClient = "blueadmin-launcher";

    /// <summary>Most tiles BlueAdmin keeps for an organization (contract 2.5).</summary>
    public const int MaxTiles = 24;

    private static readonly TimeSpan Keep = TimeSpan.FromHours(1), KeepFailure = TimeSpan.FromMinutes(5);

    /// <summary>The tiles <paramref name="user"/> sees, using <paramref name="accessToken"/> (their token for BlueOffice).</summary>
    public async Task<IReadOnlyList<LauncherTile>> ForAsync(ClaimsPrincipal user, string? accessToken, CancellationToken ct)
    {
        // Guests get no launcher.read (BlueID 1.38 §3.5: invalid_grant).
        var guest = user.FindFirst("acct")?.Value == "guest";
        if (guest || string.IsNullOrWhiteSpace(options.ApiUrl) || string.IsNullOrWhiteSpace(options.Resource) || string.IsNullOrEmpty(accessToken)
            || user.FindFirst("tid")?.Value is not { Length: > 0 } tid || user.FindFirst("sub")?.Value is not { Length: > 0 } sub)
        {
            return [];
        }

        var key = $"launcher-tiles:{tid}:{sub}";
        if (cache.TryGetValue(key, out IReadOnlyList<LauncherTile>? kept) && kept is not null)
        {
            return kept;
        }

        IReadOnlyList<LauncherTile> tiles;
        TimeSpan keep;
        try
        {
            (tiles, keep) = await FetchAsync(accessToken, ct);
        }
        catch (Exception e) when (e is BlueIdException or HttpRequestException or JsonException or InvalidOperationException
            || (e is TaskCanceledException && !ct.IsCancellationRequested))
        {
            log.LogInformation("No custom app tiles for tenant {Tenant}: {Reason}", tid, e.Message);
            (tiles, keep) = ([], KeepFailure);
        }

        cache.Set(key, tiles, keep);
        return tiles;
    }

    private async Task<(IReadOnlyList<LauncherTile> Tiles, TimeSpan Keep)> FetchAsync(string accessToken, CancellationToken ct)
    {
        var exchange = services.GetService<IBlueIdTokenExchange>() ?? throw new InvalidOperationException("BlueID is not configured.");
        var token = await exchange.ExchangeAsync(accessToken, options.Resource!, "launcher.read", ct);
        using var client = http.CreateClient(HttpClient);
        client.Timeout = TimeSpan.FromSeconds(5);
        using var req = new HttpRequestMessage(HttpMethod.Get, new Uri(new Uri(options.ApiUrl!.TrimEnd('/') + "/"), "api/launcher/tiles"));
        req.Headers.Authorization = new AuthenticationHeaderValue("Bearer", token.AccessToken);
        req.Headers.Accept.Add(new MediaTypeWithQualityHeaderValue("application/json"));
        using var res = await client.SendAsync(req, ct);
        if (!res.IsSuccessStatusCode)
        {
            throw new HttpRequestException($"BlueAdmin answered {(int)res.StatusCode}.");
        }

        using var doc = JsonDocument.Parse(await res.Content.ReadAsStringAsync(ct));
        var tiles = new List<LauncherTile>();
        if (doc.RootElement.TryGetProperty("items", out var items) && items.ValueKind == JsonValueKind.Array)
        {
            foreach (var i in items.EnumerateArray())
            {
                if (tiles.Count >= MaxTiles)
                {
                    break;
                }

                var id = Text(i, "id");
                var name = Text(i, "name");
                var url = Text(i, "url");
                var icon = Text(i, "iconUrl");
                // url and iconUrl are always https (contract 2.5); anything else is left out rather than linked.
                if (id is null || name is null || !IsHttps(url) || (icon is not null && !IsHttps(icon)))
                {
                    continue;
                }

                tiles.Add(new LauncherTile(id, name, url!, Text(i, "description"), icon));
            }
        }

        // Cache-Control: private, max-age=3600 — never longer than an hour (contract 2.5).
        var age = res.Headers.CacheControl?.MaxAge;
        var keep = age is { } a && a > TimeSpan.Zero && a < Keep ? a : Keep;
        return (tiles, keep);
    }

    private static string? Text(JsonElement e, string name) =>
        e.TryGetProperty(name, out var v) && v.ValueKind == JsonValueKind.String && v.GetString() is { Length: > 0 } s ? s : null;

    private static bool IsHttps(string? url) =>
        Uri.TryCreate(url, UriKind.Absolute, out var u) && u.Scheme == Uri.UriSchemeHttps;
}

/// <summary><c>GET /api/launcher/tiles</c>: the organization's custom app tiles for the signed-in person (BlueAdmin contract 2.5).</summary>
public static class LauncherTileEndpoints
{
    /// <summary>Maps the endpoint.</summary>
    public static void MapLauncherTiles(this IEndpointRouteBuilder app) =>
        app.MapGet("/api/launcher/tiles", async (HttpContext ctx, LauncherTiles tiles, CancellationToken ct) =>
        {
            // The desktop apps send their bearer token; the web app's BFF session keeps the one of its sign-in.
            var header = ctx.Request.Headers.Authorization.ToString();
            var token = header.StartsWith("Bearer ", StringComparison.OrdinalIgnoreCase)
                ? header["Bearer ".Length..].Trim()
                : await ctx.GetTokenAsync(Auth.BlueIdSetup.CookieScheme, "access_token");
            var items = await tiles.ForAsync(ctx.User, token, ct);
            ctx.Response.Headers.CacheControl = "private, no-store";
            return Results.Ok(new { items });
        }).RequireAuthorization(Auth.AuthSetup.UserPolicy);
}
