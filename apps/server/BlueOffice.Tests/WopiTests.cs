using System.Collections.Concurrent;
using System.Globalization;
using System.Net;
using System.Net.Http.Json;
using System.Text;
using System.Text.Json;
using BlueOffice.Api.Sessions;
using BlueOffice.Infrastructure.Hosts;
using Microsoft.AspNetCore.Builder;
using Microsoft.AspNetCore.Hosting;
using Microsoft.AspNetCore.Http;
using Microsoft.AspNetCore.TestHost;
using Microsoft.EntityFrameworkCore;
using Microsoft.Extensions.DependencyInjection;
using Microsoft.Extensions.DependencyInjection.Extensions;
using Xunit;

namespace BlueOffice.Tests;

/// <summary>A user of the fake WOPI host, found by access token.</summary>
public sealed record WopiTokenUser(string Id, string Name, bool CanWrite = true);

/// <summary>
/// WOPI host ([MS-WOPI] §3.3.5) used to test BlueOffice as a WOPI client. Follows the host rules of the Microsoft WOPI
/// documentation (read 2026-12-07, docs/wopi-bluedrive.md §5): 409 + <c>X-WOPI-Lock</c> on a lock mismatch (empty when
/// unlocked), PutFile on an unlocked file only when it is empty, GetLock, UnlockAndRelock (<c>X-WOPI-OldLock</c>),
/// 401 for an expired token and 404 for a user who lost access.
/// </summary>
public sealed class FakeWopiHost : IAsyncDisposable
{
    /// <summary>Access token of the first user.</summary>
    public const string Token = "wopi-access-token";

    /// <summary>Access token of a second user.</summary>
    public const string TokenB = "wopi-access-token-b";

    private int _proofChecks;
    private int _proofFailures;

    private FakeWopiHost(WebApplication app, bool testServer)
    {
        App = app;
        _server = testServer ? app.GetTestServer() : null;
    }

    private readonly TestServer? _server;

    /// <summary>App.</summary>
    public WebApplication App { get; }

    /// <summary>In-memory server (not set when listening on a real port).</summary>
    public TestServer Server => _server ?? throw new InvalidOperationException("The host listens on a real port.");

    /// <summary>Users by access token.</summary>
    public ConcurrentDictionary<string, WopiTokenUser> Tokens { get; } = new()
    {
        [Token] = new("wopi-user", "Phạm Minh"),
        [TokenB] = new("wopi-user-b", "Lê Thu"),
    };

    /// <summary>Tokens the host treats as expired (401).</summary>
    public ConcurrentDictionary<string, bool> Expired { get; } = new();

    /// <summary>Tokens whose user lost access to every file (404).</summary>
    public ConcurrentDictionary<string, bool> Revoked { get; } = new();

    /// <summary>Content by file id.</summary>
    public ConcurrentDictionary<string, byte[]> Files { get; } = new() { ["doc1"] = "wopi v1"u8.ToArray() };

    /// <summary>File names (default <c>{id}.docx</c>).</summary>
    public ConcurrentDictionary<string, string> Names { get; } = new();

    /// <summary>Version by file id.</summary>
    public ConcurrentDictionary<string, int> Versions { get; } = new() { ["doc1"] = 1 };

    /// <summary>Lock by file id.</summary>
    public ConcurrentDictionary<string, string> Locks { get; } = new();

    /// <summary>Validates the proof headers of every request when set ([MS-WOPI] proof keys).</summary>
    public WopiProofValidator? Proofs { get; set; }

    /// <summary>Number of requests whose proof was checked.</summary>
    public int ProofChecks => _proofChecks;

    /// <summary>Number of requests with an invalid proof.</summary>
    public int ProofFailures => _proofFailures;

    /// <summary>CheckFileInfo <c>DisablePrint</c> / <c>DisableExport</c> (e.g. a mail sensitivity label).</summary>
    public bool NoPrintNoExport { get; set; }

    /// <summary>CheckFileInfo <c>PostMessageOrigin</c> (with Close / Sharing / FileVersion messages); null = none.</summary>
    public string? PostMessageOrigin { get; set; }

    /// <summary>CheckFileInfo <c>SupportsRename</c> + <c>UserCanRename</c>.</summary>
    public bool CanRename { get; set; }

    /// <summary>Names RenameFile refuses (400 + <c>X-WOPI-InvalidFileNameError</c>), without extension.</summary>
    public HashSet<string> TakenNames { get; } = new(StringComparer.OrdinalIgnoreCase);

    /// <summary>CheckFileInfo sends <c>Version</c> as a JSON number (seen in some hosts).</summary>
    public bool NumericVersion { get; set; }

    /// <summary>Overrides received ("LOCK", "PUT", …) with the X-WOPI-Lock value and the caller's token.</summary>
    public ConcurrentQueue<(string Op, string? Lock, string Token)> Calls { get; } = new();

    /// <summary><c>X-WOPI-Editors</c> of each successful PutFile.</summary>
    public ConcurrentQueue<string> Editors { get; } = new();

    /// <summary>Starts the host.</summary>
    public static async Task<FakeWopiHost> StartAsync(string? listenUrl = null)
    {
        var builder = WebApplication.CreateBuilder();
        if (listenUrl is null)
        {
            builder.WebHost.UseTestServer();
        }
        else
        {
            // A real port, for tools outside the process (Microsoft WOPI Validator).
            builder.WebHost.UseUrls(listenUrl);
        }

        var app = builder.Build();
        var host = new FakeWopiHost(app, listenUrl is null);
        host.Map(app);
        await app.StartAsync();
        return host;
    }

    // WOPI JSON property names are PascalCase (BaseFileName, …): no camelCase policy.
    private static readonly JsonSerializerOptions Pascal = new();

    private string NameOf(string id) => Names.TryGetValue(id, out var n) ? n : id + ".docx";

    private static string TokenOf(HttpRequest r) => r.Query["access_token"].ToString();

    private IResult LockMismatch(HttpResponse res, string id)
    {
        // [MS-WOPI] Lock/Unlock/RefreshLock/PutFile: 409 always carries the current lock, "" when unlocked.
        res.Headers["X-WOPI-Lock"] = Locks.TryGetValue(id, out var current) ? current : "";
        res.Headers["X-WOPI-LockFailureReason"] = "Lock mismatch";
        return Results.StatusCode(409);
    }

    private void Map(WebApplication app)
    {
        app.Use(async (ctx, next) =>
        {
            // [MS-WOPI] §3.3.1: access_token query parameter.
            var token = TokenOf(ctx.Request);
            if (!Tokens.ContainsKey(token) || Expired.ContainsKey(token))
            {
                ctx.Response.StatusCode = 401;
                return;
            }

            if (Revoked.ContainsKey(token))
            {
                ctx.Response.StatusCode = 404;
                return;
            }

            if (Proofs is { } proofs)
            {
                // The host checks that the request comes from the WOPI client it trusts (discovery proof keys).
                Interlocked.Increment(ref _proofChecks);
                var r = ctx.Request;
                var url = $"{r.Scheme}://{r.Host}{r.PathBase}{r.Path}{r.QueryString}";
                if (!proofs.IsValid(token, url, r.Headers[WopiProof.ProofHeader], r.Headers[WopiProof.ProofOldHeader], r.Headers[WopiProof.TimeStampHeader], DateTimeOffset.UtcNow))
                {
                    Interlocked.Increment(ref _proofFailures);
                    ctx.Response.StatusCode = 500;
                    return;
                }
            }

            await next();
        });

        // CheckFileInfo §3.3.5.1.1
        app.MapGet("/wopi/files/{id}", (string id, HttpRequest req) =>
        {
            if (!Files.TryGetValue(id, out var c))
            {
                return Results.NotFound();
            }

            var user = Tokens[TokenOf(req)];
            return Results.Json(new
            {
                BaseFileName = NameOf(id),
                OwnerId = "owner",
                Size = c.Length,
                Version = NumericVersion ? (object)Versions[id] : Versions[id].ToString(CultureInfo.InvariantCulture),
                UserId = user.Id,
                UserFriendlyName = user.Name,
                UserCanWrite = user.CanWrite,
                SupportsLocks = true,
                SupportsGetLock = true,
                SupportsUpdate = true,
                SupportsRename = CanRename,
                UserCanRename = CanRename,
                DisablePrint = NoPrintNoExport,
                DisableExport = NoPrintNoExport,
                PostMessageOrigin,
                ClosePostMessage = PostMessageOrigin is not null,
                FileSharingPostMessage = PostMessageOrigin is not null,
                FileVersionPostMessage = PostMessageOrigin is not null,
            }, Pascal);
        });

        // GetFile §3.3.5.3.1
        app.MapGet("/wopi/files/{id}/contents", (string id, HttpResponse res) =>
        {
            res.Headers["X-WOPI-ItemVersion"] = Versions[id].ToString(CultureInfo.InvariantCulture);
            return Results.Bytes(Files[id]);
        });

        // PutFile §3.3.5.3.2
        app.MapPost("/wopi/files/{id}/contents", async (string id, HttpRequest req, HttpResponse res) =>
        {
            var l = req.Headers["X-WOPI-Lock"].ToString();
            Calls.Enqueue(("PUT", l, TokenOf(req)));
            if (Locks.TryGetValue(id, out var current) ? current != l : Files[id].Length > 0)
            {
                // Locked by another lock, or unlocked with content: only an empty file may be written unlocked.
                return LockMismatch(res, id);
            }

            using var ms = new MemoryStream();
            await req.Body.CopyToAsync(ms);
            Files[id] = ms.ToArray();
            Editors.Enqueue(req.Headers["X-WOPI-Editors"].ToString());
            var v = Versions.AddOrUpdate(id, 1, (_, x) => x + 1);
            res.Headers["X-WOPI-ItemVersion"] = v.ToString(CultureInfo.InvariantCulture);
            return Results.Ok();
        });

        // Lock / GetLock / Unlock / RefreshLock / UnlockAndRelock / PutRelativeFile / RenameFile (X-WOPI-Override)
        app.MapPost("/wopi/files/{id}", async (string id, HttpRequest req, HttpResponse res) =>
        {
            var op = req.Headers["X-WOPI-Override"].ToString();
            var l = req.Headers["X-WOPI-Lock"].ToString();
            var oldLock = req.Headers["X-WOPI-OldLock"].ToString();
            Calls.Enqueue((op == "LOCK" && oldLock.Length > 0 ? "UNLOCK_AND_RELOCK" : op, l, TokenOf(req)));
            var held = Locks.TryGetValue(id, out var current);
            switch (op)
            {
                case "GET_LOCK":
                    res.Headers["X-WOPI-Lock"] = held ? current : "";
                    return Results.Ok();
                case "LOCK" when oldLock.Length > 0:
                    if (!held || current != oldLock)
                    {
                        return LockMismatch(res, id);
                    }

                    Locks[id] = l;
                    return Results.Ok();
                case "LOCK" when held && current != l:
                    return LockMismatch(res, id);
                case "LOCK":
                    Locks[id] = l;
                    return Results.Ok();
                case "REFRESH_LOCK" or "UNLOCK" when !held || current != l:
                    return LockMismatch(res, id);
                case "REFRESH_LOCK":
                    return Results.Ok();
                case "UNLOCK":
                    Locks.TryRemove(id, out _);
                    return Results.Ok();
                case "PUT_RELATIVE":
                    {
                        var name = req.Headers["X-WOPI-SuggestedTarget"].ToString();
                        using var ms = new MemoryStream();
                        await req.Body.CopyToAsync(ms);
                        var newId = "rel" + Files.Count.ToString(CultureInfo.InvariantCulture);
                        Files[newId] = ms.ToArray();
                        Versions[newId] = 1;
                        return Results.Json(new { Name = name, Url = $"http://wopi/wopi/files/{newId}?access_token=x" }, Pascal);
                    }

                case "RENAME_FILE" when held && current != l:
                    return LockMismatch(res, id);
                case "RENAME_FILE":
                    {
                        // X-WOPI-RequestedName is UTF-7 (ASCII names in these tests) and has no extension.
                        var stem = req.Headers["X-WOPI-RequestedName"].ToString();
                        if (TakenNames.Contains(stem))
                        {
                            res.Headers["X-WOPI-InvalidFileNameError"] = "A file with this name already exists.";
                            return Results.StatusCode(400);
                        }

                        Names[id] = stem + Path.GetExtension(NameOf(id));
                        return Results.Json(new { Name = stem }, Pascal);
                    }

                default:
                    return Results.StatusCode(501);
            }
        });
    }

    /// <inheritdoc />
    public async ValueTask DisposeAsync()
    {
        await App.StopAsync();
        await App.DisposeAsync();
    }
}

public sealed class WopiTests : IAsyncLifetime
{
    private const string HostOrigin = "https://wopi.example";

    private FakeWopiHost _wopi = null!;
    private TestApp _app = null!;

    public async Task InitializeAsync()
    {
        _wopi = await FakeWopiHost.StartAsync();
        _app = new TestApp(wopi: _wopi.Server, settings: new() { ["Hosts:1:AllowedOrigins:0"] = HostOrigin });

        // Like a real WOPI host: trust the proof keys published in the BlueOffice discovery.
        var discovery = System.Xml.Linq.XDocument.Parse(await _app.CreateClient().GetStringAsync(new Uri("/hosting/discovery", UriKind.Relative)));
        _wopi.Proofs = WopiProofValidator.FromDiscovery(discovery);
    }

    public async Task DisposeAsync()
    {
        _app.Dispose();
        await _wopi.DisposeAsync();
    }

    private static Uri EditUri(string action, string file) =>
        new($"/edit?action={action}&WOPISrc=" + Uri.EscapeDataString($"http://wopi/wopi/files/{file}"), UriKind.Relative);

    private static FormUrlEncodedContent Form(string token, long? ttl = null)
    {
        // WOPI hosts POST access_token (+ access_token_ttl) as form fields to the action URL (Microsoft "host page").
        var fields = new List<KeyValuePair<string, string>> { new("access_token", token) };
        if (ttl is { } t)
        {
            fields.Add(new("access_token_ttl", t.ToString(CultureInfo.InvariantCulture)));
        }

        return new FormUrlEncodedContent(fields);
    }

    private Task<JsonElement> OpenAsync(string token = FakeWopiHost.Token, string action = "edit", string file = "doc1", long? ttl = null) =>
        OpenAsync(_app, token, action, file, ttl);

    private static async Task<JsonElement> OpenAsync(TestApp app, string token, string action = "edit", string file = "doc1", long? ttl = null)
    {
        using var form = Form(token, ttl);
        var res = await app.CreateClient().PostAsync(EditUri(action, file), form);
        Assert.Equal(HttpStatusCode.OK, res.StatusCode);
        return await res.Content.ReadFromJsonAsync<JsonElement>();
    }

    private HttpClient SessionClient(JsonElement s)
    {
        var c = _app.CreateClient();
        c.DefaultRequestHeaders.Add(SessionEndpoints.TokenHeader, s.GetProperty("sessionToken").GetString());
        return c;
    }

    private static string Sid(JsonElement s) => s.GetProperty("sessionId").GetString()!;

    private Task<WsClient> JoinAsync(JsonElement s) =>
        _app.ConnectAsync($"{s.GetProperty("collab").GetProperty("url").GetString()}&token={s.GetProperty("sessionToken").GetString()}");

    private static Task<HttpResponseMessage> SaveAsync(HttpClient c, JsonElement s, string content, bool overwrite = false) =>
        c.PostAsync(new Uri($"/api/sessions/{Sid(s)}/checkpoint?save=true{(overwrite ? "&overwrite=true" : "")}", UriKind.Relative), new ByteArrayContent(Encoding.UTF8.GetBytes(content)));

    private static async Task<string?> ModeAsync(HttpClient c, JsonElement s) =>
        (await c.GetFromJsonAsync<JsonElement>(new Uri($"/api/sessions/{Sid(s)}", UriKind.Relative))).GetProperty("mode").GetString();

    [Fact]
    public async Task OpensEditsSavesUnderLockAndUnlocks()
    {
        var s = await OpenAsync();
        Assert.Equal("wopi", s.GetProperty("protocol").GetString());
        Assert.Equal("edit", s.GetProperty("mode").GetString());
        Assert.Equal("doc1.docx", s.GetProperty("file").GetProperty("name").GetString());
        Assert.Equal("Phạm Minh", s.GetProperty("user").GetProperty("name").GetString());

        var sid = Sid(s);
        var c = SessionClient(s);
        Assert.Equal("wopi v1", Encoding.UTF8.GetString(await c.GetByteArrayAsync(new Uri($"/api/sessions/{sid}/contents", UriKind.Relative))));

        await using (var ws = await JoinAsync(s))
        {
            await ws.WaitEventAsync("welcome");
            await CollabTests.Eventually(() => _wopi.Locks.ContainsKey("doc1"));
            await ws.SendAsync([0, 2, 1, 4]);
            var r = await SaveAsync(c, s, "wopi v2");
            var body = await r.Content.ReadFromJsonAsync<JsonElement>();
            Assert.Equal("saved", body.GetProperty("outcome").GetString());
            Assert.Equal("2", body.GetProperty("version").GetString());
        }

        Assert.Equal("wopi v2", Encoding.UTF8.GetString(_wopi.Files["doc1"]));
        await CollabTests.Eventually(() => !_wopi.Locks.ContainsKey("doc1"));
        var calls = _wopi.Calls.ToList();
        var lockId = calls.First(x => x.Op == "LOCK").Lock;
        Assert.False(string.IsNullOrEmpty(lockId));
        Assert.Equal(lockId, calls.First(x => x.Op == "PUT").Lock);
        Assert.Contains(calls, x => x.Op == "UNLOCK" && x.Lock == lockId);

        // WOPI has no version history.
        Assert.Equal(HttpStatusCode.NotImplemented, (await c.GetAsync(new Uri($"/api/sessions/{sid}/versions", UriKind.Relative))).StatusCode);
        Assert.Equal(HttpStatusCode.NotImplemented, (await c.GetAsync(new Uri($"/api/sessions/{sid}/versions/1/contents", UriKind.Relative))).StatusCode);
    }

    [Fact]
    public async Task EveryRequestCarriesAValidProofAndTheSessionFollowsTheFileVersion()
    {
        _wopi.NumericVersion = true;
        _wopi.Versions["doc1"] = 41;
        var s = await OpenAsync();
        Assert.Equal("41", s.GetProperty("file").GetProperty("version").GetString());
        var c = SessionClient(s);

        // No collaboration room: the checkpoint is written with PutFile and returns X-WOPI-ItemVersion.
        var r = await (await SaveAsync(c, s, "wopi v42")).Content.ReadFromJsonAsync<JsonElement>();
        Assert.Equal("42", r.GetProperty("version").GetString());
        var info = await c.GetFromJsonAsync<JsonElement>(new Uri($"/api/sessions/{Sid(s)}", UriKind.Relative));
        Assert.Equal("42", info.GetProperty("file").GetProperty("version").GetString());

        // Offline sync against the current version is a plain save (no conflict copy).
        var sync = await (await c.PostAsync(new Uri($"/api/sessions/{Sid(s)}/sync?baseVersion=42", UriKind.Relative), new ByteArrayContent("offline"u8.ToArray())))
            .Content.ReadFromJsonAsync<JsonElement>();
        Assert.Equal("saved", sync.GetProperty("outcome").GetString());

        Assert.True(_wopi.ProofChecks >= 3, $"{_wopi.ProofChecks} checks");
        Assert.Equal(0, _wopi.ProofFailures);
    }

    [Fact]
    public async Task ASaveOutsideARoomTakesAShortLock()
    {
        // A WOPI host refuses PutFile on an unlocked file that has content (409): BlueOffice locks, writes, unlocks.
        var s = await OpenAsync();
        var r = await (await SaveAsync(SessionClient(s), s, "wopi v2")).Content.ReadFromJsonAsync<JsonElement>();
        Assert.Equal("saved", r.GetProperty("outcome").GetString());
        Assert.Equal("wopi v2", Encoding.UTF8.GetString(_wopi.Files["doc1"]));
        var ops = _wopi.Calls.Where(x => x.Op is "LOCK" or "PUT" or "UNLOCK").ToList();
        Assert.Equal(["LOCK", "PUT", "UNLOCK"], ops.Select(x => x.Op));
        Assert.Single(ops.Select(x => x.Lock).Distinct());
        Assert.Empty(_wopi.Locks);
    }

    [Fact]
    public async Task ASaveOutsideARoomNeverOverwritesAFileLockedElsewhere()
    {
        var s = await OpenAsync();
        _wopi.Locks["doc1"] = "another-editor";
        var res = await SaveAsync(SessionClient(s), s, "mine");
        Assert.Equal(HttpStatusCode.Conflict, res.StatusCode);
        Assert.Equal("wopi v1", Encoding.UTF8.GetString(_wopi.Files["doc1"]));
        Assert.Equal("another-editor", _wopi.Locks["doc1"]);
    }

    [Fact]
    public async Task TwoPeopleEditTogetherUnderOneLock()
    {
        var a = await OpenAsync();
        var b = await OpenAsync(FakeWopiHost.TokenB);
        Assert.Equal("Lê Thu", b.GetProperty("user").GetProperty("name").GetString());
        await using var wa = await JoinAsync(a);
        await wa.WaitEventAsync("welcome");
        await using var wb = await JoinAsync(b);
        await wb.WaitEventAsync("welcome");
        await CollabTests.Eventually(() => _wopi.Locks.ContainsKey("doc1"));
        await wa.SendAsync([0, 2, 1, 4]);
        await wb.SendAsync([0, 2, 1, 5]);

        // Each update reaches the other client once the room has applied it; a checkpoint posted before that would
        // be older than the room's last change and only ask for a fresh one ("requested").
        await wb.WaitBinaryAsync([0, 2, 1, 4]);
        await wa.WaitBinaryAsync([0, 2, 1, 5]);

        var r = await (await SaveAsync(SessionClient(a), a, "together")).Content.ReadFromJsonAsync<JsonElement>();
        Assert.Equal("saved", r.GetProperty("outcome").GetString());
        Assert.Equal("together", Encoding.UTF8.GetString(_wopi.Files["doc1"]));

        // One room, one lock for both; X-WOPI-Editors names everyone who edited since the last save.
        Assert.Single(_wopi.Calls, x => x.Op == "LOCK");
        var editors = _wopi.Editors.Last().Split(',');
        Assert.Contains("wopi-user", editors);
        Assert.Contains("wopi-user-b", editors);
    }

    [Fact]
    public async Task LosingTheLockStopsSavingAndTurnsTheRoomReadOnly()
    {
        var s = await OpenAsync();
        var c = SessionClient(s);
        await using var ws = await JoinAsync(s);
        await ws.WaitEventAsync("welcome");
        await CollabTests.Eventually(() => _wopi.Locks.ContainsKey("doc1"));

        // Someone else took the file (lock expired and was taken elsewhere): the host answers 409.
        _wopi.Locks["doc1"] = "stolen";
        await ws.SendAsync([0, 2, 1, 4]);
        var res = await SaveAsync(c, s, "mine");
        Assert.Equal(HttpStatusCode.Conflict, res.StatusCode);
        Assert.Equal("wopi v1", Encoding.UTF8.GetString(_wopi.Files["doc1"]));
        Assert.Equal("stolen", _wopi.Locks["doc1"]);
        await CollabTests.Eventually(() => ModeAsync(c, s).GetAwaiter().GetResult() == "view");
    }

    [Fact]
    public async Task AVersionChangedElsewhereIsAConflictUntilTheUserOverwrites()
    {
        var s = await OpenAsync();
        var c = SessionClient(s);
        await using var ws = await JoinAsync(s);
        await ws.WaitEventAsync("welcome");
        await CollabTests.Eventually(() => _wopi.Locks.ContainsKey("doc1"));

        // The host changed the file itself (e.g. an upload in its UI): the version no longer matches the room's.
        _wopi.Files["doc1"] = "uploaded"u8.ToArray();
        _wopi.Versions["doc1"] = 7;
        await ws.SendAsync([0, 2, 1, 4]);
        var conflict = await SaveAsync(c, s, "mine");
        Assert.Equal(HttpStatusCode.Conflict, conflict.StatusCode);
        Assert.Equal("7", (await conflict.Content.ReadFromJsonAsync<JsonElement>()).GetProperty("currentVersion").GetString());
        Assert.Equal("uploaded", Encoding.UTF8.GetString(_wopi.Files["doc1"]));

        var r = await (await SaveAsync(c, s, "mine", overwrite: true)).Content.ReadFromJsonAsync<JsonElement>();
        Assert.Equal("saved", r.GetProperty("outcome").GetString());
        Assert.Equal("8", r.GetProperty("version").GetString());
        Assert.Equal("mine", Encoding.UTF8.GetString(_wopi.Files["doc1"]));
    }

    [Fact]
    public async Task AnExpiredTokenIsReportedAndARefreshedTokenSaves()
    {
        // access_token_ttl: milliseconds since 1970-01-01 UTC (absolute).
        var ttl = DateTimeOffset.UtcNow.AddHours(10).ToUnixTimeMilliseconds();
        var s = await OpenAsync(ttl: ttl);
        Assert.Equal(ttl, s.GetProperty("accessTokenExpiresAt").GetDateTimeOffset().ToUnixTimeMilliseconds());
        var c = SessionClient(s);

        _wopi.Expired[FakeWopiHost.Token] = true;
        var res = await SaveAsync(c, s, "late");
        Assert.Equal(HttpStatusCode.Unauthorized, res.StatusCode);
        Assert.Equal("token-expired", (await res.Content.ReadFromJsonAsync<JsonElement>()).GetProperty("outcome").GetString());
        Assert.Equal("wopi v1", Encoding.UTF8.GetString(_wopi.Files["doc1"]));

        // The host hands a new token for the same user (POST /refresh).
        _wopi.Tokens["wopi-new-token"] = _wopi.Tokens[FakeWopiHost.Token];
        var refreshed = await c.PostAsJsonAsync(new Uri($"/api/sessions/{Sid(s)}/refresh", UriKind.Relative), new { token = "wopi-new-token" });
        Assert.Equal(HttpStatusCode.OK, refreshed.StatusCode);
        var r = await (await SaveAsync(c, s, "late")).Content.ReadFromJsonAsync<JsonElement>();
        Assert.Equal("saved", r.GetProperty("outcome").GetString());

        // A token of another user cannot continue the session.
        var other = await c.PostAsJsonAsync(new Uri($"/api/sessions/{Sid(s)}/refresh", UriKind.Relative), new { token = FakeWopiHost.TokenB });
        Assert.Equal(HttpStatusCode.Forbidden, other.StatusCode);
    }

    [Fact]
    public async Task InARoomAnExpiredTokenSavesWithAnotherEditorsToken()
    {
        var a = await OpenAsync();
        var b = await OpenAsync(FakeWopiHost.TokenB);
        await using var wa = await JoinAsync(a);
        await wa.WaitEventAsync("welcome");
        await using var wb = await JoinAsync(b);
        await wb.WaitEventAsync("welcome");
        await CollabTests.Eventually(() => _wopi.Locks.ContainsKey("doc1"));

        _wopi.Expired[FakeWopiHost.Token] = true;
        await wa.SendAsync([0, 2, 1, 4]);
        var r = await (await SaveAsync(SessionClient(a), a, "saved by b")).Content.ReadFromJsonAsync<JsonElement>();
        Assert.Equal("saved", r.GetProperty("outcome").GetString());
        Assert.Equal("saved by b", Encoding.UTF8.GetString(_wopi.Files["doc1"]));
        Assert.Equal(FakeWopiHost.TokenB, _wopi.Calls.Last(x => x.Op == "PUT").Token);
    }

    [Fact]
    public async Task AnExpiredTokenKeepsAViewSessionButLostAccessClosesIt()
    {
        var s = await OpenAsync(action: "view");
        var c = SessionClient(s);
        _wopi.Expired[FakeWopiHost.Token] = true;
        var r = await c.PostAsync(new Uri($"/api/sessions/{Sid(s)}/refresh", UriKind.Relative), null);
        Assert.Equal(HttpStatusCode.OK, r.StatusCode);
        Assert.Equal("view", await ModeAsync(c, s));

        // 404 (or 403) is a lost permission: the session ends (docs/wopi-bluedrive.md §5).
        _wopi.Expired.Clear();
        _wopi.Revoked[FakeWopiHost.Token] = true;
        r = await c.PostAsync(new Uri($"/api/sessions/{Sid(s)}/refresh", UriKind.Relative), null);
        Assert.Equal("none", (await r.Content.ReadFromJsonAsync<JsonElement>()).GetProperty("mode").GetString());
        Assert.NotEqual(HttpStatusCode.OK, (await c.GetAsync(new Uri($"/api/sessions/{Sid(s)}", UriKind.Relative))).StatusCode);
    }

    [Fact]
    public async Task ASaveOfAUserWhoLostAccessIsReportedAndEndsTheSession()
    {
        var a = await OpenAsync();
        await using var wa = await JoinAsync(a);
        await wa.WaitEventAsync("welcome");
        await CollabTests.Eventually(() => _wopi.Locks.ContainsKey("doc1"));
        var before = _wopi.Files["doc1"];

        _wopi.Revoked[FakeWopiHost.Token] = true;
        await wa.SendAsync([0, 2, 1, 4]);
        var c = SessionClient(a);
        var r = await (await SaveAsync(c, a, "after")).Content.ReadFromJsonAsync<JsonElement>();
        Assert.Equal("failed", r.GetProperty("outcome").GetString());
        Assert.Equal("no-access", r.GetProperty("reason").GetString());
        Assert.Equal(before, _wopi.Files["doc1"]);

        // Not at the next permission check: the session is gone when the answer arrives.
        Assert.NotEqual(HttpStatusCode.OK, (await c.GetAsync(new Uri($"/api/sessions/{Sid(a)}", UriKind.Relative))).StatusCode);
    }

    [Fact]
    public async Task TheViewActionAndLegacyFilesOpenReadOnly()
    {
        Assert.Equal("view", (await OpenAsync(action: "view")).GetProperty("mode").GetString());

        // PutFile cannot change the type of a file and the editors save OOXML: a .doc is never written back.
        _wopi.Files["notes"] = "doc"u8.ToArray();
        _wopi.Versions["notes"] = 1;
        _wopi.Names["notes"] = "notes.doc";
        Assert.Equal("view", (await OpenAsync(file: "notes")).GetProperty("mode").GetString());
    }

    /// <summary>The start of an OpenDocument package: the stored <c>mimetype</c> entry (ODF 1.3 Part 2, §3.3).</summary>
    internal static byte[] OdfHead(string mediaType, string rest = "")
    {
        var mt = Encoding.ASCII.GetBytes(mediaType);
        var b = new List<byte>();
        b.AddRange("PK\u0003\u0004"u8.ToArray());
        b.AddRange(new byte[] { 20, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0 });
        b.AddRange(BitConverter.GetBytes(mt.Length));
        b.AddRange(BitConverter.GetBytes(mt.Length));
        b.AddRange(new byte[] { 8, 0, 0, 0 });
        b.AddRange("mimetype"u8.ToArray());
        b.AddRange(mt);
        b.AddRange(Encoding.UTF8.GetBytes(rest));
        return [.. b];
    }

    private sealed class OdfConverter : BlueOffice.Domain.IDocumentConverter
    {
        public List<(string Name, BlueOffice.Domain.ConversionTarget Target, string Content)> Calls { get; } = [];

        public bool Fail { get; set; }

        public async Task<BlueOffice.Domain.ConversionResult> ConvertAsync(Stream input, string fileName, BlueOffice.Domain.ConversionTarget target, CancellationToken ct)
        {
            using var r = new StreamReader(input);
            var content = await r.ReadToEndAsync(ct);
            Calls.Add((fileName, target, content));
            if (Fail)
            {
                throw new BlueOffice.Domain.ConversionException("not a document");
            }

            var mt = BlueOffice.Domain.ConversionTargets.MediaType(target);
            return new BlueOffice.Domain.ConversionResult(OdfHead(mt, "<" + content + ">"), mt, "out." + BlueOffice.Domain.ConversionTargets.Extension(target));
        }
    }

    [Fact]
    public async Task OdfFilesAreViewOnlyByDefaultAndCannotBeSaved()
    {
        var before = OdfHead("application/vnd.oasis.opendocument.text");
        _wopi.Files["notes"] = before;
        _wopi.Versions["notes"] = 1;
        _wopi.Names["notes"] = "notes.odt";
        using var form = Form(FakeWopiHost.Token);
        var opened = await _app.CreateClient().PostAsync(EditUri("edit", "notes"), form);
        Assert.Equal(HttpStatusCode.OK, opened.StatusCode);
        var s = await opened.Content.ReadFromJsonAsync<JsonElement>();
        Assert.Equal("view", s.GetProperty("mode").GetString());
        var c = _app.CreateClient();
        c.DefaultRequestHeaders.Add(SessionEndpoints.TokenHeader, s.GetProperty("sessionToken").GetString());
        Assert.Equal(HttpStatusCode.Forbidden, (await SaveAsync(c, s, "docx bytes")).StatusCode);
        var r = await c.PostAsync(new Uri($"/api/sessions/{Sid(s)}/checkpoint?save=true", UriKind.Relative), new ByteArrayContent(before));
        Assert.Equal(HttpStatusCode.Forbidden, r.StatusCode);
        Assert.Equal(before, _wopi.Files["notes"]);
        Assert.Equal(1, _wopi.Versions["notes"]);
    }

    [Fact]
    public async Task OdfFilesAreEditedAndSavedInTheirOwnType()
    {
        var converter = new OdfConverter();
        using var app = _app.WithWebHostBuilder(b => b.UseSetting("Wopi:OdfEditing", "true").ConfigureServices(s =>
        {
            s.RemoveAll<BlueOffice.Domain.IDocumentConverter>();
            s.AddSingleton<BlueOffice.Domain.IDocumentConverter>(converter);
        }));

        // This app instance publishes its own proof keys.
        var discovery = System.Xml.Linq.XDocument.Parse(
            await app.CreateClient().GetStringAsync(new Uri("/hosting/discovery", UriKind.Relative)));
        _wopi.Proofs = WopiProofValidator.FromDiscovery(discovery);
        Assert.Equal(3, discovery.Descendants("action").Count(a => (string?)a.Attribute("name") == "edit" && (string?)a.Attribute("ext") is ("odt" or "ods" or "odp")));
        _wopi.Files["notes"] = OdfHead("application/vnd.oasis.opendocument.text");
        _wopi.Versions["notes"] = 1;
        _wopi.Names["notes"] = "notes.odt";
        using var form = Form(FakeWopiHost.Token);
        var opened = await app.CreateClient().PostAsync(EditUri("edit", "notes"), form);
        Assert.Equal(HttpStatusCode.OK, opened.StatusCode);
        var s = await opened.Content.ReadFromJsonAsync<JsonElement>();
        Assert.Equal("edit", s.GetProperty("mode").GetString());
        var c = app.CreateClient();
        c.DefaultRequestHeaders.Add(SessionEndpoints.TokenHeader, s.GetProperty("sessionToken").GetString());

        // The editor saves OOXML: the host file gets an .odt converted from it.
        var r = await SaveAsync(c, s, "docx bytes");
        Assert.Equal(HttpStatusCode.OK, r.StatusCode);
        var call = Assert.Single(converter.Calls);
        Assert.Equal(("content.docx", BlueOffice.Domain.ConversionTarget.Odt, "docx bytes"), call);
        Assert.Equal(OdfHead("application/vnd.oasis.opendocument.text", "<docx bytes>"), _wopi.Files["notes"]);

        // Content already in the file's type is written as it is.
        var odt = OdfHead("application/vnd.oasis.opendocument.text", "own");
        r = await c.PostAsync(new Uri($"/api/sessions/{Sid(s)}/checkpoint?save=true", UriKind.Relative), new ByteArrayContent(odt));
        Assert.Equal(HttpStatusCode.OK, r.StatusCode);
        Assert.Single(converter.Calls);
        Assert.Equal(odt, _wopi.Files["notes"]);

        // Another OpenDocument type is not the file's type: converted (and refused when it cannot be).
        converter.Fail = true;
        r = await c.PostAsync(new Uri($"/api/sessions/{Sid(s)}/checkpoint?save=true", UriKind.Relative), new ByteArrayContent(OdfHead("application/vnd.oasis.opendocument.spreadsheet")));
        Assert.Equal(HttpStatusCode.UnprocessableEntity, r.StatusCode);
        Assert.Equal(odt, _wopi.Files["notes"]);
    }

    [Fact]
    public async Task PostMessageSettingsReachTheSessionOnlyForAnAllowedOrigin()
    {
        // No PostMessageOrigin: no PostMessage.
        Assert.Equal(JsonValueKind.Null, (await OpenAsync(action: "view")).GetProperty("postMessage").ValueKind);

        _wopi.PostMessageOrigin = HostOrigin + "/";
        var pm = (await OpenAsync(action: "edit")).GetProperty("postMessage");
        Assert.Equal(HostOrigin, pm.GetProperty("origin").GetString());
        Assert.True(pm.GetProperty("close").GetBoolean());
        Assert.True(pm.GetProperty("sharing").GetBoolean());
        Assert.True(pm.GetProperty("versions").GetBoolean());
        Assert.False(pm.GetProperty("editNotification").GetBoolean());

        // An origin the host is not configured to embed from is ignored.
        _wopi.PostMessageOrigin = "https://evil.example";
        Assert.Equal(JsonValueKind.Null, (await OpenAsync(action: "view")).GetProperty("postMessage").ValueKind);
        _wopi.PostMessageOrigin = null;
    }

    [Fact]
    public async Task RenameFollowsTheHostAndSendsTheLock()
    {
        // The host does not allow renaming: the session says so and the server refuses.
        var s = await OpenAsync(action: "edit");
        Assert.False(s.GetProperty("permissions").GetProperty("rename").GetBoolean());
        var refused = await SessionClient(s).PostAsJsonAsync(new Uri($"/api/sessions/{Sid(s)}/rename", UriKind.Relative), new { name = "Plan.docx" });
        Assert.Equal(HttpStatusCode.Forbidden, refused.StatusCode);

        _wopi.CanRename = true;
        Assert.False((await OpenAsync(action: "view")).GetProperty("permissions").GetProperty("rename").GetBoolean());
        s = await OpenAsync(action: "edit");
        Assert.True(s.GetProperty("permissions").GetProperty("rename").GetBoolean());
        var c = SessionClient(s);

        // A name the host refuses: 400 with the host's reason.
        _wopi.TakenNames.Add("Taken");
        var taken = await c.PostAsJsonAsync(new Uri($"/api/sessions/{Sid(s)}/rename", UriKind.Relative), new { name = "Taken.docx" });
        Assert.Equal(HttpStatusCode.BadRequest, taken.StatusCode);
        Assert.Contains("already exists", await taken.Content.ReadAsStringAsync(), StringComparison.Ordinal);

        var ok = await c.PostAsJsonAsync(new Uri($"/api/sessions/{Sid(s)}/rename", UriKind.Relative), new { name = "Plan 2027.docx" });
        ok.EnsureSuccessStatusCode();
        Assert.Equal("Plan 2027.docx", (await ok.Content.ReadFromJsonAsync<JsonElement>()).GetProperty("name").GetString());
        Assert.Equal("Plan 2027.docx", _wopi.Names["doc1"]);
        _wopi.CanRename = false;
    }

    [Fact]
    public async Task DisablePrintAndDisableExportReachTheSession()
    {
        _wopi.NoPrintNoExport = true;
        var s = await OpenAsync(action: "view");
        var p = s.GetProperty("permissions");
        Assert.False(p.GetProperty("print").GetBoolean());
        Assert.False(p.GetProperty("download").GetBoolean());
        var c = SessionClient(s);
        foreach (var action in new[] { "print", "export", "download" })
        {
            var r = await c.PostAsJsonAsync(new Uri($"/api/sessions/{Sid(s)}/audit", UriKind.Relative), new { action, detail = "x" });
            Assert.Equal(HttpStatusCode.Forbidden, r.StatusCode);
        }

        _wopi.NoPrintNoExport = false;
        var allowed = (await OpenAsync(action: "view")).GetProperty("permissions");
        Assert.True(allowed.GetProperty("print").GetBoolean());
        Assert.True(allowed.GetProperty("download").GetBoolean());
    }

    [Fact]
    public async Task EditNewOpensAnEmptyFileAndTheFirstSaveFillsIt()
    {
        _wopi.Files["new1"] = [];
        _wopi.Versions["new1"] = 1;
        _wopi.Names["new1"] = "Bảng tính.xlsx";
        var s = await OpenAsync(action: "editnew", file: "new1");
        Assert.Equal("edit", s.GetProperty("mode").GetString());
        Assert.Equal(0, s.GetProperty("file").GetProperty("size").GetInt64());
        var r = await (await SaveAsync(SessionClient(s), s, "first content")).Content.ReadFromJsonAsync<JsonElement>();
        Assert.Equal("saved", r.GetProperty("outcome").GetString());
        Assert.Equal("first content", Encoding.UTF8.GetString(_wopi.Files["new1"]));
    }

    [Fact]
    public async Task ABrowserFormPostGetsTheEditorPage()
    {
        // The host page POSTs the form into an iframe: the answer is a page, not JSON.
        using var form = Form(FakeWopiHost.Token);
        using var req = new HttpRequestMessage(HttpMethod.Post, EditUri("edit", "doc1")) { Content = form };
        req.Headers.Accept.ParseAdd("text/html,application/xhtml+xml,*/*;q=0.8");
        var res = await _app.CreateClient().SendAsync(req);
        Assert.Equal(HttpStatusCode.OK, res.StatusCode);
        Assert.Equal("text/html", res.Content.Headers.ContentType?.MediaType);
        var csp = string.Join(';', res.Headers.GetValues("Content-Security-Policy"));
        Assert.Contains("frame-ancestors " + HostOrigin, csp, StringComparison.Ordinal);
        var html = await res.Content.ReadAsStringAsync();
        Assert.Contains("sessionStorage", html, StringComparison.Ordinal);
        Assert.Contains("/edit?wopi=1", html, StringComparison.Ordinal);

        // The host token never reaches the page; only the BlueOffice session does.
        Assert.DoesNotContain(FakeWopiHost.Token, html, StringComparison.Ordinal);
    }

    [Theory]
    [InlineData("vi-VN", "/edit?wopi=1&lang=vi-VN")]
    [InlineData("vi-vn", "/edit?wopi=1&lang=vi-VN")]
    [InlineData("en-us", "/edit?wopi=1&lang=en-US")]
    [InlineData("en-GB", "/edit?wopi=1&lang=en-US")]
    [InlineData("fr-FR", "/edit?wopi=1')")]
    [InlineData(null, "/edit?wopi=1')")]
    public async Task TheHostsUiLanguageReachesTheEditor(string? ui, string expected)
    {
        // [MS-WOPI] UI_LLCC: Vietnamese or English; other languages keep the editor's default (English).
        using var form = Form(FakeWopiHost.Token);
        var uri = EditUri("view", "doc1") + (ui is null ? "" : "&ui=" + ui);
        using var req = new HttpRequestMessage(HttpMethod.Post, new Uri(uri, UriKind.Relative)) { Content = form };
        req.Headers.Accept.ParseAdd("text/html");
        var html = await (await _app.CreateClient().SendAsync(req)).Content.ReadAsStringAsync();
        Assert.Contains(expected, html, StringComparison.Ordinal);
    }

    [Fact]
    public async Task TheClientSpeaksGetLockAndUnlockAndRelock()
    {
        var client = _app.Services.GetRequiredService<IWopiClient>();
        var host = _app.Services.GetRequiredService<HostRegistry>().Find("wopihost")!;
        var ctx = new BlueOffice.Domain.HostCallContext(host, FakeWopiHost.Token);

        Assert.Equal("", await client.GetLockAsync(ctx, "doc1", default));
        await client.LockAsync(ctx, "doc1", "lock-a", TimeSpan.FromMinutes(30), default);
        Assert.Equal("lock-a", await client.GetLockAsync(ctx, "doc1", default));

        await client.UnlockAndRelockAsync(ctx, "doc1", "lock-a", "lock-b", default);
        Assert.Equal("lock-b", await client.GetLockAsync(ctx, "doc1", default));
        var e = await Assert.ThrowsAsync<BlueOffice.Domain.HostConflictException>(() => client.UnlockAndRelockAsync(ctx, "doc1", "lock-a", "lock-c", default));
        Assert.Equal("lock-b", e.CurrentLockId);

        await client.UnlockAsync(ctx, "doc1", "lock-b", default);
        Assert.Equal("", await client.GetLockAsync(ctx, "doc1", default));
        var unlocked = await Assert.ThrowsAsync<BlueOffice.Domain.HostConflictException>(() => client.UnlockAsync(ctx, "doc1", "lock-b", default));
        Assert.Equal("", unlocked.CurrentLockId);
    }

    [Fact]
    public async Task AMultiTenantWopiHostNamesTheTenantInItsToken()
    {
        // BlueDrive and BlueMail: the WOPI access token is the agreed JWT (JWKS, aud=blueoffice, tid, fid).
        await using var drive = await MockDrive.StartAsync();
        using var app = new TestApp(drive, _wopi.Server, new()
        {
            ["Hosts:1:TenantFromToken"] = "true",
            ["Hosts:1:JwksUrl"] = "http://mock/.well-known/jwks.json",
            ["Hosts:1:Issuer"] = "http://mock-bluedrive",
            ["Hosts:1:Audience"] = "blueoffice",
        });
        var proofs = System.Xml.Linq.XDocument.Parse(await app.CreateClient().GetStringAsync(new Uri("/hosting/discovery", UriKind.Relative)));
        _wopi.Proofs = WopiProofValidator.FromDiscovery(proofs);

        var good = await drive.TokenAsync("wopi-user", "doc1", tenantId: "tenant-a");
        var noTenant = await drive.TokenAsync("wopi-user", "doc1");
        var otherFile = await drive.TokenAsync("wopi-user", "doc2", tenantId: "tenant-a");
        foreach (var t in new[] { good, noTenant, otherFile })
        {
            _wopi.Tokens[t] = new WopiTokenUser("wopi-user", "Phạm Minh");
        }

        var s = await OpenAsync(app, good);
        Assert.Equal("edit", s.GetProperty("mode").GetString());
        foreach (var bad in new[] { noTenant, otherFile, "not-a-jwt" })
        {
            _wopi.Tokens.TryAdd(bad, new WopiTokenUser("wopi-user", "Phạm Minh"));
            using var form = Form(bad);
            Assert.Equal(HttpStatusCode.Forbidden, (await app.CreateClient().PostAsync(EditUri("edit", "doc1"), form)).StatusCode);
        }

        using var scope = app.Services.CreateScope();
        var db = scope.ServiceProvider.GetRequiredService<BlueOffice.Infrastructure.Data.BlueOfficeDbContext>();
        Assert.All(await db.AuditEntries.ToListAsync(), e => Assert.Equal("tenant-a", e.TenantId));
    }

    [Fact]
    public async Task HostRejectsRequestsWithoutAValidProof()
    {
        // A host that trusts another client's keys refuses BlueOffice (the session cannot open).
        using var other = System.Security.Cryptography.RSA.Create(2048);
        _wopi.Proofs = new WopiProofValidator(other, null);
        using var form = Form(FakeWopiHost.Token);
        var res = await _app.CreateClient().PostAsync(EditUri("edit", "doc1"), form);
        Assert.False(res.IsSuccessStatusCode);
        Assert.True(_wopi.ProofFailures > 0);
    }

    [Fact]
    public async Task ConflictCopyUsesPutRelativeFile()
    {
        var s = await OpenAsync();
        _wopi.Files["doc1"] = "changed elsewhere"u8.ToArray();
        _wopi.Versions["doc1"] = 5;
        var c = SessionClient(s);
        var r = await (await c.PostAsync(new Uri($"/api/sessions/{Sid(s)}/sync?baseVersion=1", UriKind.Relative), new ByteArrayContent("offline"u8.ToArray())))
            .Content.ReadFromJsonAsync<JsonElement>();
        Assert.Equal("conflict-copy", r.GetProperty("outcome").GetString());
        var id = r.GetProperty("conflictCopy").GetProperty("id").GetString()!;
        Assert.Equal("offline", Encoding.UTF8.GetString(_wopi.Files[id]));
        Assert.Equal("changed elsewhere", Encoding.UTF8.GetString(_wopi.Files["doc1"]));

        // The suggested target is UTF-7 encoded ([MS-WOPI] §3.3.5.4.1).
        Assert.Contains(_wopi.Calls, x => x.Op == "PUT_RELATIVE");
    }

    [Fact]
    public async Task RejectsForeignWopiSrcAndBadToken()
    {
        var anon = _app.CreateClient();
        Assert.Equal(HttpStatusCode.Forbidden, (await anon.GetAsync(new Uri("/edit?WOPISrc=" + Uri.EscapeDataString("http://evil/wopi/files/doc1") + "&access_token=x", UriKind.Relative))).StatusCode);
        Assert.Equal(HttpStatusCode.Forbidden, (await anon.GetAsync(new Uri("/edit?WOPISrc=" + Uri.EscapeDataString("http://wopi/wopi/files/doc1") + "&access_token=wrong", UriKind.Relative))).StatusCode);
    }

    [Fact]
    public async Task DiscoveryListsViewEditAndEditNew()
    {
        var xml = await _app.CreateClient().GetStringAsync(new Uri("/hosting/discovery", UriKind.Relative));
        var doc = System.Xml.Linq.XDocument.Parse(xml);
        var apps = doc.Descendants("app").Select(a => (string?)a.Attribute("name")).ToList();
        Assert.Equal<string?>(["BlueDoc", "BlueSheet", "BlueSlide"], apps);
        string[] Actions(string ext) => doc.Descendants("action").Where(a => (string?)a.Attribute("ext") == ext).Select(a => (string)a.Attribute("name")!).ToArray();
        foreach (var ext in new[] { "docx", "xlsx", "pptx" })
        {
            Assert.Equal(["view", "edit", "editnew"], Actions(ext));
        }

        // PutFile cannot change a file's type and the editors save OOXML: legacy binaries are view only. So are OpenDocument
        // files unless Wopi:OdfEditing (OdfFilesAreEditedAndSavedInTheirOwnType).
        foreach (var ext in new[] { "doc", "xls", "ppt", "odt", "ods", "odp" })
        {
            Assert.Equal(["view"], Actions(ext));
        }

        Assert.All(doc.Descendants("action"), a =>
        {
            var url = (string?)a.Attribute("urlsrc");
            Assert.StartsWith($"http://localhost/edit?action={(string?)a.Attribute("name")}&", url, StringComparison.Ordinal);
            Assert.Contains("<ui=UI_LLCC&>", url, StringComparison.Ordinal);
        });
        Assert.All(doc.Descendants("action").Where(a => (string?)a.Attribute("name") != "view"), a => Assert.Equal("locks,update", (string?)a.Attribute("requires")));

        // proof-key: CSP PUBLICKEYBLOB (value) + modulus/exponent; no rotation configured, so old = current.
        var key = Assert.Single(doc.Descendants("proof-key"));
        var blob = Convert.FromBase64String((string)key.Attribute("value")!);
        var modulus = Convert.FromBase64String((string)key.Attribute("modulus")!);
        Assert.Equal(256, modulus.Length);
        Assert.Equal(20 + 256, blob.Length);
        Assert.Equal(new byte[] { 0x06, 0x02, 0, 0, 0x00, 0xA4, 0, 0, (byte)'R', (byte)'S', (byte)'A', (byte)'1' }, blob.Take(12).ToArray());
        Assert.Equal(modulus[^1], blob[20]);
        Assert.Equal("AQAB", (string?)key.Attribute("exponent"));
        Assert.Equal((string?)key.Attribute("value"), (string?)key.Attribute("oldvalue"));
    }

    [Fact]
    public void Utf7EncodesNonAscii() =>
        Assert.Equal("B+AOE-o c+AOE-o", Utf7.Encode("Báo cáo"));
}

/// <summary>
/// Runs Microsoft's WOPI Validator (github.com/microsoft/wopi-validator-core, MIT; not a dependency) against the fake WOPI
/// host, to check that the host BlueOffice is tested against follows the rules a real host must follow. Only when
/// <c>WOPI_VALIDATOR_DLL</c> names a built <c>Microsoft.Office.WopiValidator.dll</c>; results in the test output.
/// </summary>
public sealed class WopiValidatorRun(Xunit.Abstractions.ITestOutputHelper output)
{
    [Fact]
    public async Task TheFakeHostPassesTheWopiValidator()
    {
        var dll = Environment.GetEnvironmentVariable("WOPI_VALIDATOR_DLL");
        if (string.IsNullOrEmpty(dll))
        {
            return;
        }

        using var probe = new System.Net.Sockets.TcpListener(IPAddress.Loopback, 0);
        probe.Start();
        var port = ((IPEndPoint)probe.LocalEndpoint).Port;
        probe.Stop();
        await using var host = await FakeWopiHost.StartAsync($"http://127.0.0.1:{port}");
        host.Files["validator"] = [];
        host.Versions["validator"] = 1;
        host.Names["validator"] = "validator.wopitest";

        // Groups that apply to a WOPI host without containers, rename, sharing or co-auth locks. ProofKeys is left out:
        // the command-line validator signs with no key (only Microsoft's hosted validator holds the Office keys), so a
        // host checking proofs cannot pass it; BlueOffice's own proofs are tested in WopiTests.
        string[] groups = ["CheckFileInfoSchema", "BaseWopiViewing", "Locks", "GetLock", "EditFlows", "FileVersion"];
        var report = new StringBuilder();
        var failed = new List<string>();
        foreach (var group in groups)
        {
            var args = $"\"{dll}\" --wopisrc http://127.0.0.1:{port}/wopi/files/validator --token {FakeWopiHost.Token} --token_ttl 0 --testgroup {group}";
            using var p = System.Diagnostics.Process.Start(new System.Diagnostics.ProcessStartInfo("dotnet", args)
            {
                RedirectStandardOutput = true,
                RedirectStandardError = true,
                WorkingDirectory = Path.GetDirectoryName(dll)!,
            })!;
            var stdout = p.StandardOutput.ReadToEndAsync();
            var stderr = p.StandardError.ReadToEndAsync();
            await p.WaitForExitAsync();
            report.Append(await stdout).Append(await stderr);
            if (p.ExitCode != 0)
            {
                failed.Add(group);
            }
        }

        output.WriteLine(report.ToString());
        var file = Environment.GetEnvironmentVariable("WOPI_VALIDATOR_REPORT");
        if (!string.IsNullOrEmpty(file))
        {
            await File.WriteAllTextAsync(file, report.ToString());
        }

        Assert.True(failed.Count == 0, "WOPI Validator groups failed: " + string.Join(", ", failed));
    }
}
