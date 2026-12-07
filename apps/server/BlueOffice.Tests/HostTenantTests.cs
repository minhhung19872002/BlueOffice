using System.Net;
using System.Net.Http.Json;
using System.Text.Json;
using BlueOffice.Api.Sessions;
using BlueOffice.Infrastructure.Data;
using Microsoft.EntityFrameworkCore;
using Microsoft.Extensions.DependencyInjection;
using Xunit;

namespace BlueOffice.Tests;

/// <summary>The BlueID tenant of sessions opened from a host (<c>Hosts:N:TenantId</c>, <c>Hosts:N:TenantFromToken</c>).</summary>
public sealed class HostTenantTests : IAsyncLifetime
{
    private MockDrive _drive = null!;

    public async Task InitializeAsync() => _drive = await MockDrive.StartAsync();

    public async Task DisposeAsync() => await _drive.DisposeAsync();

    private async Task<HttpResponseMessage> OpenAsync(TestApp app, string fileId) =>
        await app.CreateClient().PostAsJsonAsync(
            new Uri("/api/sessions", UriKind.Relative), new { host = "bluedrive", fileId, token = await _drive.TokenAsync("u2", fileId) });

    [Fact]
    public async Task AHostSessionWritesInTheHostsTenant()
    {
        using var app = new TestApp(_drive, settings: new() { ["Hosts:0:TenantId"] = "tenant-drive" });
        var fileId = await _drive.CreateFileAsync("a.docx", "v1");
        await _drive.SetPermsAsync(fileId, "u2", view: true, edit: true);

        var res = await OpenAsync(app, fileId);
        Assert.Equal(HttpStatusCode.Created, res.StatusCode);
        var s = await res.Content.ReadFromJsonAsync<JsonElement>();
        await using (var ws = await app.ConnectAsync($"{s.GetProperty("collab").GetProperty("url").GetString()}&token={s.GetProperty("sessionToken").GetString()}"))
        {
            await ws.WaitEventAsync("welcome");
        }

        using var scope = app.Services.CreateScope();
        var db = scope.ServiceProvider.GetRequiredService<BlueOfficeDbContext>();
        var room = await db.CollabSessions.SingleAsync();
        Assert.Equal("tenant-drive", room.TenantId);
        Assert.Equal(EditorSession.RoomKeyOf("bluedrive", "tenant-drive", fileId), room.RoomKey);
        Assert.All(await db.AuditEntries.ToListAsync(), e => Assert.Equal("tenant-drive", e.TenantId));
    }

    [Fact]
    public async Task AMultiTenantHostMustNameTheTenantInItsToken()
    {
        using var app = new TestApp(_drive, settings: new() { ["Hosts:0:TenantFromToken"] = "true" });
        var fileId = await _drive.CreateFileAsync("a.docx", "v1");
        await _drive.SetPermsAsync(fileId, "u2", view: true, edit: true);
        Assert.Equal(HttpStatusCode.Forbidden, (await OpenAsync(app, fileId)).StatusCode);
    }

    [Fact]
    public void RoomsOfTwoTenantsNeverShareAKey()
    {
        Assert.Equal("bluedrive/f1", EditorSession.RoomKeyOf("bluedrive", "", "f1"));
        Assert.NotEqual(EditorSession.RoomKeyOf("bluedrive", "a", "f1"), EditorSession.RoomKeyOf("bluedrive", "b", "f1"));
    }
}
