using System.Net;
using System.Net.Http.Headers;
using System.Net.Http.Json;
using System.Text;
using System.Text.Json;
using BlueOffice.Domain;
using BlueOffice.Infrastructure.Data;
using Microsoft.AspNetCore.Mvc.Testing;
using Microsoft.EntityFrameworkCore;
using Microsoft.Extensions.DependencyInjection;
using Xunit;

namespace BlueOffice.Tests;

/// <summary>
/// BlueAdmin product administration contract 1.0 (BlueAdmin <c>docs/05-hop-dong-quan-tri.md</c>) as BlueOffice serves it:
/// tokens and roles (2), envelope and header (3.1, 1), ETag writes (3.4), summary (4), card (5), offboarding (6, 8),
/// settings and their effect (9), reports (10), audit (11), links (12), health (13), error codes (14).
/// </summary>
public sealed class BlueAdminContractTests : IDisposable
{
    private readonly FakeBlueId _id = new();
    private readonly TestApp _app;
    private readonly FakeBlueId.Person _admin = FakeBlueId.Person.Member(roles: ["Office.Admin"]);

    public BlueAdminContractTests() => _app = new TestApp(blueId: _id);

    public void Dispose() => _app.Dispose();

    private HttpClient Client(string? token, string lang = "en")
    {
        var c = _app.CreateClient(new WebApplicationFactoryClientOptions { BaseAddress = new Uri("https://localhost") });
        if (token is not null)
        {
            c.DefaultRequestHeaders.Authorization = new AuthenticationHeaderValue("Bearer", token);
        }

        c.DefaultRequestHeaders.AcceptLanguage.ParseAdd(lang);
        return c;
    }

    private HttpClient Admin(string lang = "en") => Client(_id.AccessToken(_admin, scope: "office.admin"), lang);

    private HttpClient Member(FakeBlueId.Person p) => Client(_id.AccessToken(p));

    private static Uri U(string path) => new(path, UriKind.Relative);

    private static async Task<JsonElement> Body(HttpResponseMessage r) => await r.Content.ReadFromJsonAsync<JsonElement>();

    private static async Task<string?> Code(HttpResponseMessage r) => (await Body(r)).GetProperty("errors")[0].GetProperty("code").GetString();

    private static void Contract(HttpResponseMessage r) =>
        Assert.Equal("1.0", r.Headers.GetValues("BlueAdmin-Contract").Single());

    private async Task SignInAsync(FakeBlueId.Person p) =>
        Assert.Equal(HttpStatusCode.OK, (await Member(p).GetAsync(U("/api/me"))).StatusCode);

    [Fact]
    public async Task OnlyAdministratorsOfBlueOfficeGetIn()
    {
        var none = await Client(null).GetAsync(U("/blueadmin/v1/summary"));
        Assert.Equal(HttpStatusCode.Unauthorized, none.StatusCode);
        Contract(none);
        Assert.Equal("unauthorized", await Code(none));

        var person = FakeBlueId.Person.Member(roles: ["Office.Admin"]);
        var ordinary = await Member(person).GetAsync(U("/blueadmin/v1/summary"));
        Assert.Equal(HttpStatusCode.Forbidden, ordinary.StatusCode);
        Assert.Equal("insufficient_scope", await Code(ordinary));

        var notAdmin = await Client(_id.AccessToken(FakeBlueId.Person.Member(), scope: "office.admin")).GetAsync(U("/blueadmin/v1/summary"));
        Assert.Equal(HttpStatusCode.Forbidden, notAdmin.StatusCode);
        Assert.Equal("forbidden", await Code(notAdmin));

        // A global administrator of the tenant counts (BlueID claim bid_admin_roles).
        var global = await Client(_id.AccessToken(FakeBlueId.Person.Member(), scope: "office.admin", adminRoles: ["GLOBAL_ADMIN"])).GetAsync(U("/blueadmin/v1/summary"));
        Assert.Equal(HttpStatusCode.OK, global.StatusCode);
        // The product's own admin role (BlueID contract 1.27 §3.1, D66) counts; another product's does not.
        var office = await Client(_id.AccessToken(FakeBlueId.Person.Member(), scope: "office.admin", adminRoles: ["OFFICE_ADMIN"])).GetAsync(U("/blueadmin/v1/summary"));
        Assert.Equal(HttpStatusCode.OK, office.StatusCode);
        var mail = await Client(_id.AccessToken(FakeBlueId.Person.Member(), scope: "office.admin", adminRoles: ["MAIL_ADMIN", "DRIVE_ADMIN"])).GetAsync(U("/blueadmin/v1/summary"));
        Assert.Equal(HttpStatusCode.Forbidden, mail.StatusCode);

        var ok = await Admin().GetAsync(U("/blueadmin/v1/summary"));
        Assert.Equal(HttpStatusCode.OK, ok.StatusCode);
        Contract(ok);
        var body = await Body(ok);
        Assert.True(body.GetProperty("success").GetBoolean());
        Assert.Equal("OFFICE", body.GetProperty("data").GetProperty("product").GetString());
        Assert.Contains(body.GetProperty("data").GetProperty("metrics").EnumerateArray(), m => m.GetProperty("key").GetString() == "storageUsed");
    }

    [Fact]
    public async Task TheAdminCentresOwnTokenReadsOnly()
    {
        var app = Client(_id.AppToken(FakeBlueId.TenantA, "blueadmin", ["AdminCenter.Read"]));
        Assert.Equal(HttpStatusCode.OK, (await app.GetAsync(U("/blueadmin/v1/summary"))).StatusCode);
        Assert.Equal(HttpStatusCode.OK, (await app.GetAsync(U("/blueadmin/v1/health"))).StatusCode);
        Assert.Equal(HttpStatusCode.OK, (await app.GetAsync(U("/blueadmin/v1/reports/activeUsers?period=D7"))).StatusCode);
        var settings = await app.GetAsync(U("/blueadmin/v1/settings"));
        Assert.Equal(HttpStatusCode.Forbidden, settings.StatusCode);
        Assert.Equal("insufficient_scope", await Code(settings));

        var noRole = await Client(_id.AppToken(FakeBlueId.TenantA, "blueadmin", [])).GetAsync(U("/blueadmin/v1/summary"));
        Assert.Equal(HttpStatusCode.Forbidden, noRole.StatusCode);
    }

    private async Task<(JsonElement Data, string Etag)> SettingsAsync(HttpClient c)
    {
        var r = await c.GetAsync(U("/blueadmin/v1/settings"));
        Assert.Equal(HttpStatusCode.OK, r.StatusCode);
        var data = (await Body(r)).GetProperty("data");
        Assert.Equal(r.Headers.ETag!.Tag, data.GetProperty("etag").GetString());
        return (data, r.Headers.ETag.Tag);
    }

    private static async Task<HttpResponseMessage> PatchAsync(HttpClient c, string path, object values, string? etag)
    {
        using var req = new HttpRequestMessage(HttpMethod.Patch, path) { Content = JsonContent.Create(new { values }) };
        if (etag is not null)
        {
            req.Headers.TryAddWithoutValidation("If-Match", etag);
        }

        return await c.SendAsync(req);
    }

    [Fact]
    public async Task SettingsAreWrittenWithEtagsAtomicallyAndTakeEffect()
    {
        var admin = Admin("vi");
        var (data, etag) = await SettingsAsync(admin);
        var addins = data.GetProperty("fields").EnumerateArray().Single(f => f.GetProperty("key").GetString() == "addins");
        Assert.Equal("ALL", addins.GetProperty("value").GetString());
        Assert.Equal("Add-in người dùng được dùng", addins.GetProperty("label").GetString());
        Assert.Contains("security", addins.GetProperty("tags").EnumerateArray().Select(t => t.GetString()));

        var missing = await PatchAsync(admin, "/blueadmin/v1/settings", new { addins = "NONE" }, null);
        Assert.Equal(HttpStatusCode.PreconditionFailed, missing.StatusCode);
        Assert.Equal("if_match_required", await Code(missing));
        var stale = await PatchAsync(admin, "/blueadmin/v1/settings", new { addins = "NONE" }, "\"old\"");
        Assert.Equal("etag_mismatch", await Code(stale));

        // All or nothing: one bad key, nothing changes.
        var bad = await PatchAsync(admin, "/blueadmin/v1/settings", new { vbaMacros = "BLOCK_UPLOAD", nope = 1, linkMaxDays = -3 }, etag);
        Assert.Equal(HttpStatusCode.BadRequest, bad.StatusCode);
        var errors = (await Body(bad)).GetProperty("errors").EnumerateArray().Select(e => (e.GetProperty("code").GetString(), e.TryGetProperty("field", out var f) ? f.GetString() : null)).ToList();
        Assert.Contains(("validation_failed", null), errors);
        Assert.Contains(("field_unknown", "nope"), errors);
        Assert.Contains(("field_invalid", "linkMaxDays"), errors);
        Assert.Equal(etag, (await SettingsAsync(admin)).Etag);

        var ok = await PatchAsync(admin, "/blueadmin/v1/settings", new { vbaMacros = "BLOCK_UPLOAD", externalSharing = "DISABLED" }, etag);
        Assert.Equal(HttpStatusCode.OK, ok.StatusCode);
        Assert.NotEqual(etag, ok.Headers.ETag!.Tag);

        // No dead switch: the server applies them.
        var alice = FakeBlueId.Person.Member();
        var a = Member(alice);
        using var macro = new ByteArrayContent([1, 2, 3]);
        Assert.Equal(HttpStatusCode.UnprocessableEntity, (await a.PostAsync(U("/api/files?name=budget.xlsm"), macro)).StatusCode);
        using var plain = new ByteArrayContent(Encoding.UTF8.GetBytes("x"));
        var created = await a.PostAsync(U("/api/files?name=notes.txt"), plain);
        var fileId = (await Body(created)).GetProperty("id").GetString();
        var link = await a.PostAsJsonAsync(U($"/api/files/{fileId}/links"), new { role = "viewer" });
        Assert.Equal(HttpStatusCode.Forbidden, link.StatusCode);

        var policy = await a.GetFromJsonAsync<JsonElement>(U("/api/org/policy"));
        Assert.Equal("DISABLED", policy.GetProperty("externalSharing").GetString());
        Assert.Equal("docx", policy.GetProperty("defaultFormats").GetProperty("doc").GetString());

        // Another tenant keeps its own policy.
        var carol = Member(FakeBlueId.Person.Member(FakeBlueId.TenantB));
        Assert.Equal("ANYONE", (await carol.GetFromJsonAsync<JsonElement>(U("/api/org/policy"))).GetProperty("externalSharing").GetString());

        // Every write is in the audit.
        var from = DateTime.UtcNow.AddHours(-1).ToString("O");
        var to = DateTime.UtcNow.AddHours(1).ToString("O");
        var audit = await Body(await admin.GetAsync(U($"/blueadmin/v1/audit?from={from}&to={to}&action=settings.update")));
        Assert.Equal(2, audit.GetProperty("data").GetProperty("items").GetArrayLength());
    }

    [Fact]
    public async Task TheCardShowsAndBlocksAPerson()
    {
        var alice = FakeBlueId.Person.Member();
        await SignInAsync(alice);
        var admin = Admin();
        var r = await admin.GetAsync(U($"/blueadmin/v1/users/{alice.Sub}/card"));
        Assert.Equal(HttpStatusCode.OK, r.StatusCode);
        var card = (await Body(r)).GetProperty("data");
        Assert.Equal("PROVISIONED", card.GetProperty("status").GetProperty("state").GetString());
        var access = card.GetProperty("fields").EnumerateArray().Single(f => f.GetProperty("key").GetString() == "officeAccess");
        Assert.True(access.GetProperty("value").GetBoolean());
        Assert.True(access.GetProperty("editable").GetBoolean());

        var readOnly = await PatchAsync(admin, $"/blueadmin/v1/users/{alice.Sub}/card", new { documents = 3 }, r.Headers.ETag!.Tag);
        Assert.Equal("field_read_only", (await Body(readOnly)).GetProperty("errors")[1].GetProperty("code").GetString());

        var blocked = await PatchAsync(admin, $"/blueadmin/v1/users/{alice.Sub}/card", new { officeAccess = false }, r.Headers.ETag!.Tag);
        Assert.Equal(HttpStatusCode.OK, blocked.StatusCode);
        Assert.Equal("DISABLED", (await Body(blocked)).GetProperty("data").GetProperty("status").GetProperty("state").GetString());
        var refused = await Member(alice).GetAsync(U("/api/me"));
        Assert.Equal(HttpStatusCode.Forbidden, refused.StatusCode);

        var prov = await Body(await admin.GetAsync(U($"/blueadmin/v1/users/{alice.Sub}/provisioning")));
        Assert.Equal("DISABLED", prov.GetProperty("data").GetProperty("state").GetString());

        // Someone of another tenant is not found (contract 2.3).
        var carol = FakeBlueId.Person.Member(FakeBlueId.TenantB);
        await SignInAsync(carol);
        var other = await admin.PatchAsync(U($"/blueadmin/v1/users/{carol.Sub}/card"), JsonContent.Create(new { values = new { officeAccess = false } }));
        Assert.Equal(HttpStatusCode.NotFound, other.StatusCode);
        Assert.Equal("user_not_found", await Code(other));
    }

    [Fact]
    public async Task OffboardingPreviewsThenTransfersAndIsIdempotent()
    {
        var alice = FakeBlueId.Person.Member();
        var bob = FakeBlueId.Person.Member();
        await SignInAsync(bob);
        var a = Member(alice);
        using var content = new ByteArrayContent(Encoding.UTF8.GetBytes("report"));
        var created = await a.PostAsync(U("/api/files?name=report.txt"), content);
        Assert.Equal(HttpStatusCode.Created, created.StatusCode);
        var fileId = Guid.Parse((await Body(created)).GetProperty("id").GetString()!);

        var admin = Admin();
        var steps = (await Body(await admin.GetAsync(U($"/blueadmin/v1/users/{alice.Sub}/offboarding")))).GetProperty("data").GetProperty("steps");
        Assert.Contains(steps.EnumerateArray(), s => s.GetProperty("id").GetString() == "transferDocuments");
        Assert.Contains(steps.EnumerateArray(), s => s.GetProperty("id").GetString() == "revokeSessions");

        object Request(bool dryRun, string requestId) => new
        {
            steps = new object[]
            {
                new { id = "transferDocuments", parameters = new { transferTo = bob.Sub } },
                new { id = "revokeSessions" },
                new { id = "blockAccess" },
            },
            dryRun,
            requestId,
        };

        var preview = await Body(await admin.PostAsJsonAsync(U($"/blueadmin/v1/users/{alice.Sub}/offboarding"), Request(true, "r1")));
        Assert.All(preview.GetProperty("data").GetProperty("results").EnumerateArray(), x => Assert.Equal("WOULD_SUCCEED", x.GetProperty("status").GetString()));
        Assert.Equal(HttpStatusCode.OK, (await a.GetAsync(U($"/api/files/{fileId}"))).StatusCode);

        var requestId = Guid.NewGuid().ToString();
        var run = await admin.PostAsJsonAsync(U($"/blueadmin/v1/users/{alice.Sub}/offboarding"), Request(false, requestId));
        Assert.Equal(HttpStatusCode.OK, run.StatusCode);
        Assert.All((await Body(run)).GetProperty("data").GetProperty("results").EnumerateArray(), x => Assert.Equal("SUCCEEDED", x.GetProperty("status").GetString()));

        using (var scope = _app.Services.CreateScope())
        {
            var db = scope.ServiceProvider.GetRequiredService<BlueOfficeDbContext>();
            var file = await db.Files.SingleAsync(f => f.Id == fileId);
            var bobId = (await db.Users.SingleAsync(u => u.Subject == bob.Sub)).Id;
            Assert.Equal(bobId, file.OwnerId);
        }

        Assert.Equal(HttpStatusCode.Unauthorized, (await a.GetAsync(U("/api/me"))).StatusCode);

        // The same request again: the earlier result, nothing runs twice.
        var again = await Body(await admin.PostAsJsonAsync(U($"/blueadmin/v1/users/{alice.Sub}/offboarding"), Request(false, requestId)));
        Assert.All(again.GetProperty("data").GetProperty("results").EnumerateArray(), x => Assert.Equal("SUCCEEDED", x.GetProperty("status").GetString()));

        var unknown = await admin.PostAsJsonAsync(U($"/blueadmin/v1/users/{alice.Sub}/offboarding"), new { steps = new[] { new { id = "nope" } } });
        Assert.Equal(HttpStatusCode.NotFound, unknown.StatusCode);
        Assert.Equal("step_not_found", await Code(unknown));

        var audit = await Body(await admin.GetAsync(U($"/blueadmin/v1/audit?from={DateTime.UtcNow.AddHours(-1):O}&to={DateTime.UtcNow.AddHours(1):O}&action=user.offboard")));
        Assert.Equal(3, audit.GetProperty("data").GetProperty("items").GetArrayLength());
    }

    [Fact]
    public async Task APersonWhoNeverOpenedBlueOfficeCanBeOffboarded()
    {
        // Known to BlueID, never signed in to BlueOffice (contract 5.1, 6.1): 200, nothing to move; unknown people are 404.
        var dana = FakeBlueId.Person.Member();
        _id.Directory.Add(dana.Sub);
        var admin = Admin();
        var steps = await admin.GetAsync(U($"/blueadmin/v1/users/{dana.Sub}/offboarding"));
        Assert.Equal(HttpStatusCode.OK, steps.StatusCode);
        Assert.Contains("0", (await Body(steps)).GetProperty("data").GetProperty("steps")[0].GetProperty("description").GetString(), StringComparison.Ordinal);
        var card = await Body(await admin.GetAsync(U($"/blueadmin/v1/users/{dana.Sub}/card")));
        Assert.Equal("PENDING", card.GetProperty("data").GetProperty("status").GetProperty("state").GetString());

        var run = await Body(await admin.PostAsJsonAsync(U($"/blueadmin/v1/users/{dana.Sub}/offboarding"), new
        {
            steps = new object[] { new { id = "transferDocuments" }, new { id = "revokeSessions" }, new { id = "blockAccess" } },
            dryRun = false,
            requestId = Guid.NewGuid().ToString(),
        }));
        var results = run.GetProperty("data").GetProperty("results").EnumerateArray().ToDictionary(r => r.GetProperty("id").GetString()!, r => r.GetProperty("status").GetString());
        Assert.Equal("SKIPPED", results["transferDocuments"]);
        Assert.Equal("SKIPPED", results["revokeSessions"]);
        Assert.Equal("SUCCEEDED", results["blockAccess"]);

        // The block holds from the first sign-in.
        Assert.Equal(HttpStatusCode.Forbidden, (await Member(dana).GetAsync(U("/api/me"))).StatusCode);

        var ghost = await admin.GetAsync(U($"/blueadmin/v1/users/{Guid.NewGuid()}/offboarding"));
        Assert.Equal(HttpStatusCode.NotFound, ghost.StatusCode);
        Assert.Equal("user_not_found", await Code(ghost));
    }

    [Fact]
    public async Task ASupportSessionCannotWrite()
    {
        var act = new Dictionary<string, object> { ["sub"] = "operator", ["bid_support"] = true };
        var support = Client(_id.AccessToken(_admin, scope: "office.admin", act: act));
        var (_, etag) = await SettingsAsync(support);
        var r = await PatchAsync(support, "/blueadmin/v1/settings", new { addins = "NONE" }, etag);
        Assert.Equal(HttpStatusCode.Forbidden, r.StatusCode);
        Assert.Equal("support_session_read_only", await Code(r));
    }

    [Fact]
    public async Task TheAdoptionReportCountsDaysOfContentCollaborationPerPerson()
    {
        var alice = FakeBlueId.Person.Member();
        var bob = FakeBlueId.Person.Member();
        var carol = FakeBlueId.Person.Member();
        foreach (var p in new[] { alice, bob, carol })
        {
            await SignInAsync(p);
        }

        using (var scope = _app.Services.CreateScope())
        {
            var db = scope.ServiceProvider.GetRequiredService<BlueOfficeDbContext>();
            var ids = await db.Users.Where(u => u.Subject == alice.Sub || u.Subject == bob.Sub || u.Subject == carol.Sub)
                .ToDictionaryAsync(u => u.Subject, u => u.Id.ToString());
            var today = DateTime.UtcNow.Date;
            AuditEntry E(int daysAgo, string actor, AuditAction action, string tenant = FakeBlueId.TenantA) => new()
            {
                TenantId = tenant,
                At = today.AddDays(-daysAgo).AddHours(10),
                Actor = actor,
                Action = action,
                ResourceKind = ResourceKind.File,
                ResourceId = "f1",
            };
            db.AuditEntries.AddRange(
                E(1, ids[alice.Sub], AuditAction.Edit),
                E(2, ids[alice.Sub], AuditAction.Edit),
                E(2, ids[alice.Sub], AuditAction.Edit), // same day: counted once
                E(3, ids[alice.Sub], AuditAction.Open), // opening is not collaboration
                E(0, ids[alice.Sub], AuditAction.Edit), // today: outside the period (ends yesterday)
                E(1, $"{ids[alice.Sub]},{ids[bob.Sub]}", AuditAction.Edit), // a co-authoring room saved by both
                E(10, bob.Sub, AuditAction.Edit), // a host session names the person by BlueID subject
                E(4, ids[alice.Sub], AuditAction.Edit, FakeBlueId.TenantB), // another tenant
                E(1, ids[carol.Sub], AuditAction.Open));
            await db.SaveChangesAsync();
        }

        var admin = Admin();
        var list = (await Body(await admin.GetAsync(U("/blueadmin/v1/reports")))).GetProperty("data").GetProperty("items");
        var adoption = list.EnumerateArray().Single(x => x.GetProperty("name").GetString() == "adoption");
        Assert.Equal("PER_USER", adoption.GetProperty("kind").GetString());
        Assert.Equal(["D7", "D30"], adoption.GetProperty("periods").EnumerateArray().Select(x => x.GetString()));
        Assert.Equal(["user", "contentCollaboration", "lastActivityDate"], adoption.GetProperty("columns").EnumerateArray().Select(x => x.GetProperty("key").GetString()));

        static Dictionary<string, int> Days(JsonElement data) => data.GetProperty("rows").EnumerateArray()
            .ToDictionary(r => r.GetProperty("user").GetProperty("id").GetString()!, r => r.GetProperty("contentCollaboration").GetInt32());

        var week = (await Body(await admin.GetAsync(U("/blueadmin/v1/reports/adoption?period=D7")))).GetProperty("data");
        Assert.Equal(new Dictionary<string, int> { [alice.Sub] = 2, [bob.Sub] = 1 }, Days(week));
        Assert.Equal(alice.Sub, week.GetProperty("rows")[0].GetProperty("user").GetProperty("id").GetString());
        Assert.Equal(alice.Name, week.GetProperty("rows")[0].GetProperty("user").GetProperty("displayName").GetString());

        var month = (await Body(await admin.GetAsync(U("/blueadmin/v1/reports/adoption?period=D30")))).GetProperty("data");
        Assert.Equal(new Dictionary<string, int> { [alice.Sub] = 2, [bob.Sub] = 2 }, Days(month));

        // The last day in the period with a counted activity: not today (outside it), not the day a document was only opened.
        var yesterday = DateTime.UtcNow.Date.AddDays(-1).ToString("yyyy-MM-dd", System.Globalization.CultureInfo.InvariantCulture);
        Assert.All(month.GetProperty("rows").EnumerateArray(), r => Assert.Equal(yesterday, r.GetProperty("lastActivityDate").GetString()));

        Assert.Equal("period_unsupported", await Code(await admin.GetAsync(U("/blueadmin/v1/reports/adoption?period=D90"))));
    }

    [Fact]
    public async Task FeedbackIsSentByPeopleAndReadByAdministrators()
    {
        var alice = FakeBlueId.Person.Member();
        var bob = FakeBlueId.Person.Member();
        var other = FakeBlueId.Person.Member(FakeBlueId.TenantB);
        static object Body1(string kind, string text, bool contact, int? rating = null, string area = "doc") =>
            new { kind, rating, text, area, platform = "web", appVersion = "0.6.0", contactAllowed = contact };

        Assert.Equal(HttpStatusCode.Created, (await Member(alice).PostAsJsonAsync(U("/api/feedback"), Body1("PROBLEM", "Lưu chậm", contact: true, rating: 2))).StatusCode);
        Assert.Equal(HttpStatusCode.Created, (await Member(bob).PostAsJsonAsync(U("/api/feedback"), Body1("praise", "Đẹp", contact: false, area: "sheet"))).StatusCode);
        Assert.Equal(HttpStatusCode.Created, (await Member(other).PostAsJsonAsync(U("/api/feedback"), Body1("SUGGESTION", "Khác tổ chức", contact: true))).StatusCode);

        // Refused: unknown kind, empty or too long text, rating out of range, unknown area, no sign-in.
        Assert.Equal(HttpStatusCode.BadRequest, (await Member(alice).PostAsJsonAsync(U("/api/feedback"), Body1("LOVE", "x", false))).StatusCode);
        Assert.Equal(HttpStatusCode.BadRequest, (await Member(alice).PostAsJsonAsync(U("/api/feedback"), Body1("PRAISE", " ", false))).StatusCode);
        Assert.Equal(HttpStatusCode.BadRequest, (await Member(alice).PostAsJsonAsync(U("/api/feedback"), Body1("PRAISE", new string('a', 4001), false))).StatusCode);
        Assert.Equal(HttpStatusCode.BadRequest, (await Member(alice).PostAsJsonAsync(U("/api/feedback"), Body1("PRAISE", "x", false, rating: 6))).StatusCode);
        Assert.Equal(HttpStatusCode.BadRequest, (await Member(alice).PostAsJsonAsync(U("/api/feedback"), Body1("PRAISE", "x", false, area: "mail"))).StatusCode);
        Assert.Equal(HttpStatusCode.Unauthorized, (await Client(null).PostAsJsonAsync(U("/api/feedback"), Body1("PRAISE", "x", false))).StatusCode);

        var from = DateTime.UtcNow.AddDays(-1).ToString("O");
        var to = DateTime.UtcNow.AddMinutes(1).ToString("O");
        var r = await Admin("vi").GetAsync(U($"/blueadmin/v1/feedback?from={Uri.EscapeDataString(from)}&to={Uri.EscapeDataString(to)}"));
        Assert.Equal(HttpStatusCode.OK, r.StatusCode);
        Contract(r);
        var items = (await Body(r)).GetProperty("data").GetProperty("items");
        Assert.Equal(2, items.GetArrayLength()); // the other tenant's feedback is not listed

        var newest = items[0];
        Assert.Equal("PRAISE", newest.GetProperty("kind").GetString());
        Assert.Equal(JsonValueKind.Null, newest.GetProperty("rating").ValueKind);
        Assert.Equal("BlueSheet – Bảng tính", newest.GetProperty("areaLabel").GetString());
        Assert.False(newest.GetProperty("contactAllowed").GetBoolean());
        Assert.Equal(JsonValueKind.Null, newest.GetProperty("user").ValueKind); // bob did not allow contact

        var first = items[1];
        Assert.Equal("PROBLEM", first.GetProperty("kind").GetString());
        Assert.Equal(2, first.GetProperty("rating").GetInt32());
        Assert.Equal("Lưu chậm", first.GetProperty("text").GetString());
        Assert.Equal("doc", first.GetProperty("area").GetString());
        Assert.Equal("web", first.GetProperty("platform").GetString());
        Assert.Equal("0.6.0", first.GetProperty("appVersion").GetString());
        Assert.Equal(alice.Sub, first.GetProperty("user").GetProperty("id").GetString());
        Assert.Equal(alice.Name, first.GetProperty("user").GetProperty("displayName").GetString());

        // kind filter and paging.
        var problems = (await Body(await Admin().GetAsync(U($"/blueadmin/v1/feedback?from={Uri.EscapeDataString(from)}&to={Uri.EscapeDataString(to)}&kind=PROBLEM"))))
            .GetProperty("data").GetProperty("items");
        Assert.Equal(1, problems.GetArrayLength());
        var page1 = (await Body(await Admin().GetAsync(U($"/blueadmin/v1/feedback?from={Uri.EscapeDataString(from)}&to={Uri.EscapeDataString(to)}&top=1")))).GetProperty("data");
        Assert.Equal(1, page1.GetProperty("items").GetArrayLength());
        var next = page1.GetProperty("nextCursor").GetString();
        var page2 = (await Body(await Admin().GetAsync(U($"/blueadmin/v1/feedback?from={Uri.EscapeDataString(from)}&to={Uri.EscapeDataString(to)}&top=1&cursor={next}")))).GetProperty("data");
        Assert.Equal("PROBLEM", page2.GetProperty("items")[0].GetProperty("kind").GetString());
        Assert.Equal(JsonValueKind.Null, page2.GetProperty("nextCursor").ValueKind);

        Assert.Equal("validation_failed", await Code(await Admin().GetAsync(U("/blueadmin/v1/feedback?to=" + Uri.EscapeDataString(to)))));
        Assert.Equal("range_too_large", await Code(await Admin().GetAsync(U($"/blueadmin/v1/feedback?from=2026-01-01T00:00:00Z&to={Uri.EscapeDataString(to)}"))));
        Assert.Equal(HttpStatusCode.Forbidden, (await Member(alice).GetAsync(U($"/blueadmin/v1/feedback?from={Uri.EscapeDataString(from)}&to={Uri.EscapeDataString(to)}"))).StatusCode);
    }

    [Fact]
    public async Task ReportsAuditLinksHealthAndDomainsAnswerInShape()
    {
        var alice = FakeBlueId.Person.Member();
        var a = Member(alice);
        using var content = new ByteArrayContent(Encoding.UTF8.GetBytes("x"));
        var created = await a.PostAsync(U("/api/files?name=a.txt"), content);
        var fileId = (await Body(created)).GetProperty("id").GetString();
        await a.GetAsync(U($"/api/files/{fileId}/content"));
        var admin = Admin();

        var list = (await Body(await admin.GetAsync(U("/blueadmin/v1/reports")))).GetProperty("data").GetProperty("items");
        Assert.Contains(list.EnumerateArray(), x => x.GetProperty("name").GetString() == "activeUsers" && x.GetProperty("kind").GetString() == "DAILY");

        var week = (await Body(await admin.GetAsync(U("/blueadmin/v1/reports/activeUsers?period=D7")))).GetProperty("data");
        Assert.Equal(7, week.GetProperty("rows").GetArrayLength());
        Assert.Equal(DateTime.UtcNow.Date.AddDays(-1).ToString("yyyy-MM-dd"), week.GetProperty("to").GetString());

        var storage = (await Body(await admin.GetAsync(U("/blueadmin/v1/reports/storagePerUser?period=D30&top=1")))).GetProperty("data");
        Assert.Equal(alice.Sub, storage.GetProperty("rows")[0].GetProperty("user").GetProperty("id").GetString());

        Assert.Equal("period_unsupported", await Code(await admin.GetAsync(U("/blueadmin/v1/reports/activeUsers?period=D1"))));
        Assert.Equal("report_not_found", await Code(await admin.GetAsync(U("/blueadmin/v1/reports/nope"))));

        using var csvReq = new HttpRequestMessage(HttpMethod.Get, "/blueadmin/v1/reports/storagePerUser?period=D30");
        csvReq.Headers.Accept.ParseAdd("text/csv");
        var csv = await (await admin.SendAsync(csvReq)).Content.ReadAsByteArrayAsync();
        Assert.Equal([0xEF, 0xBB, 0xBF], csv[..3]);
        Assert.Contains(alice.Upn, Encoding.UTF8.GetString(csv), StringComparison.Ordinal);

        var tooLong = await admin.GetAsync(U($"/blueadmin/v1/audit?from={DateTime.UtcNow.AddDays(-100):O}&to={DateTime.UtcNow:O}"));
        Assert.Equal("range_too_large", await Code(tooLong));
        Assert.Equal("validation_failed", await Code(await admin.GetAsync(U("/blueadmin/v1/audit"))));
        var audit = (await Body(await admin.GetAsync(U($"/blueadmin/v1/audit?from={DateTime.UtcNow.AddHours(-1):O}&to={DateTime.UtcNow.AddHours(1):O}&actor={alice.Sub}&top=1")))).GetProperty("data");
        var item = audit.GetProperty("items")[0];
        Assert.Equal(alice.Sub, item.GetProperty("actor").GetProperty("id").GetString());
        Assert.Equal("a.txt", item.GetProperty("target").GetProperty("displayName").GetString());
        Assert.Equal(JsonValueKind.String, audit.GetProperty("nextCursor").ValueKind);

        var links = (await Body(await admin.GetAsync(U("/blueadmin/v1/links")))).GetProperty("data").GetProperty("items");
        Assert.Equal("admin_center", links[0].GetProperty("key").GetString());

        var health = (await Body(await admin.GetAsync(U("/blueadmin/v1/health")))).GetProperty("data");
        Assert.Equal("OPERATIONAL", health.GetProperty("status").GetString());

        var domains = (await Body(await admin.GetAsync(U("/blueadmin/v1/domains/acme.vn/records")))).GetProperty("data");
        Assert.Equal(0, domains.GetProperty("items").GetArrayLength());

        // Not implemented: 404 without a contract code (section 3.5).
        var missing = await admin.GetAsync(U("/blueadmin/v1/nothing-here"));
        Assert.Equal(HttpStatusCode.NotFound, missing.StatusCode);
        Contract(missing);
    }
}
