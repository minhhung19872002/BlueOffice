using System.Globalization;
using System.Security.Claims;
using BlueOffice.Api.Auth;
using BlueOffice.Api.Common;
using BlueOffice.Domain;
using BlueOffice.Infrastructure.Data;
using Microsoft.EntityFrameworkCore;

namespace BlueOffice.Api.BlueAdmin;

/// <summary>Product feedback: people send it from the apps, BlueAdmin reads it (contract 11.1, P-OFFICE-13).</summary>
public static class BlueAdminFeedback
{
    /// <summary>Product areas a feedback can be about.</summary>
    public static readonly string[] Areas = ["doc", "sheet", "slide", "other"];

    private static readonly string[] Platforms = ["web", "desktop"];

    /// <summary>Body of <c>POST /api/feedback</c>.</summary>
    public sealed record FeedbackRequest(string? Kind, int? Rating, string? Text, string? Area, string? Platform, string? AppVersion, bool ContactAllowed);

    /// <summary><c>POST /api/feedback</c>: a signed-in person sends feedback (no attachments, screenshots or logs).</summary>
    public static void MapFeedback(this IEndpointRouteBuilder app)
    {
        app.MapPost("/api/feedback", async (FeedbackRequest body, ClaimsPrincipal p, UserService users, BlueOfficeDbContext db, CancellationToken ct) =>
        {
            if (!Enum.TryParse<FeedbackKind>(body.Kind, ignoreCase: true, out var kind) || !Enum.IsDefined(kind) || int.TryParse(body.Kind, out _))
            {
                throw ApiException.BadRequest("kind must be PRAISE, PROBLEM or SUGGESTION.");
            }

            var text = body.Text?.Trim() ?? "";
            if (text.Length is 0 or > Feedback.MaxText)
            {
                throw ApiException.BadRequest($"text must have 1 to {Feedback.MaxText} characters.");
            }

            if (body.Rating is < 1 or > 5)
            {
                throw ApiException.BadRequest("rating must be 1 to 5.");
            }

            var area = (body.Area ?? "other").ToLowerInvariant();
            var platform = (body.Platform ?? "web").ToLowerInvariant();
            if (!Areas.Contains(area) || !Platforms.Contains(platform))
            {
                throw ApiException.BadRequest("Unknown area or platform.");
            }

            var user = await users.CurrentAsync(p, ct);
            var row = new Feedback
            {
                SubmittedAt = DateTime.UtcNow,
                Kind = kind,
                Rating = body.Rating,
                Text = text,
                Area = area,
                Platform = platform,
                AppVersion = body.AppVersion is { Length: > 0 } v ? v[..Math.Min(v.Length, 64)] : null,
                ContactAllowed = body.ContactAllowed,

                // Who sent it is kept only when the person agreed to be contacted.
                UserId = body.ContactAllowed ? user.Id : null,
            };
            db.Feedback.Add(row);
            await db.SaveChangesAsync(ct);
            return Results.Created($"/api/feedback/{row.Id}", new { id = row.Id });
        }).RequireAuthorization(AuthSetup.UserPolicy);
    }

    /// <summary>Maps <c>GET /feedback</c> on the contract's group.</summary>
    public static void MapBlueAdminFeedback(this RouteGroupBuilder g) => g.MapGet("/feedback", ListAsync);

    private static async Task<IResult> ListAsync(
        string? from, string? to, string? kind, int? top, string? cursor, HttpContext ctx, BlueOfficeDbContext db, CancellationToken ct)
    {
        var errors = new List<(string, string)>();
        if (!DateTimeOffset.TryParse(from, CultureInfo.InvariantCulture, DateTimeStyles.AssumeUniversal, out var f))
        {
            errors.Add((from is null ? "field_required" : "field_invalid", "from"));
        }

        if (!DateTimeOffset.TryParse(to, CultureInfo.InvariantCulture, DateTimeStyles.AssumeUniversal, out var e))
        {
            errors.Add((to is null ? "field_required" : "field_invalid", "to"));
        }

        FeedbackKind? wanted = null;
        if (kind is { Length: > 0 })
        {
            if (Enum.TryParse<FeedbackKind>(kind, ignoreCase: true, out var k) && Enum.IsDefined(k) && !int.TryParse(kind, out _))
            {
                wanted = k;
            }
            else
            {
                errors.Add(("field_invalid", "kind"));
            }
        }

        if (errors.Count > 0)
        {
            throw BlueAdminException.Validation(errors);
        }

        if (e < f || e - f > TimeSpan.FromDays(90))
        {
            throw BlueAdminException.BadRequest("range_too_large");
        }

        var start = f.UtcDateTime;
        var end = e.UtcDateTime;
        var query = db.Feedback.Where(x => x.SubmittedAt >= start && x.SubmittedAt < end);
        if (wanted is { } w)
        {
            query = query.Where(x => x.Kind == w);
        }

        if (cursor is not null)
        {
            var before = long.TryParse(cursor, NumberStyles.None, CultureInfo.InvariantCulture, out var c) ? c : throw BlueAdminException.BadRequest("cursor_invalid");
            query = query.Where(x => x.Id < before);
        }

        var take = Math.Clamp(top ?? 100, 1, 500);
        var page = await query.OrderByDescending(x => x.Id).Take(take + 1).ToListAsync(ct);
        var more = page.Count > take;
        page = [.. page.Take(take)];

        var ids = page.Where(x => x.ContactAllowed).Select(x => x.UserId).OfType<Guid>().Distinct().ToList();
        var people = await db.Users.Where(u => ids.Contains(u.Id)).ToDictionaryAsync(u => u.Id, ct);
        var lang = BlueAdminText.Language(ctx);
        var items = page.Select(x => new
        {
            id = "f_" + x.Id.ToString(CultureInfo.InvariantCulture),
            submittedAt = DateTime.SpecifyKind(x.SubmittedAt, DateTimeKind.Utc),
            kind = x.Kind.ToString().ToUpperInvariant(),
            rating = x.Rating,
            text = x.Text,
            area = x.Area,
            areaLabel = BlueAdminText.Get("office.area." + x.Area, lang),
            platform = x.Platform,
            appVersion = x.AppVersion,
            contactAllowed = x.ContactAllowed,
            user = x.ContactAllowed && x.UserId is { } id && people.TryGetValue(id, out var u)
                ? new { id = u.Subject, displayName = u.DisplayName, userPrincipalName = u.Email }
                : null,
        }).ToList();
        return BlueAdminContract.Ok(new { items, nextCursor = more ? page[^1].Id.ToString(CultureInfo.InvariantCulture) : null });
    }
}
