using System.Globalization;
using System.Text;
using BlueOffice.Domain;
using BlueOffice.Infrastructure.Data;
using Microsoft.EntityFrameworkCore;

namespace BlueOffice.Api.BlueAdmin;

/// <summary>Contract sections 10 (usage reports) and 11 (audit).</summary>
public static class BlueAdminReports
{
    private static readonly string[] Periods = ["D7", "D30", "D90", "D180"];

    /// <summary>Reports with fewer periods than <see cref="Periods"/> (contract 10.3: adoption is D7 | D30).</summary>
    private static readonly Dictionary<string, string[]> ReportPeriods = new() { ["adoption"] = ["D7", "D30"] };

    private static string[] PeriodsOf(string report) => ReportPeriods.GetValueOrDefault(report, Periods);

    /// <summary>Reports: name, kind, columns (key, type, chart).</summary>
    private static readonly (string Name, string Kind, (string Key, string Type, bool Chart)[] Columns)[] Reports =
    [
        ("activeUsers", "DAILY", [("date", "date", false), ("activeUsers", "int", true)]),
        ("documentActivity", "DAILY",
            [("date", "date", false), ("opened", "int", true), ("edited", "int", true), ("exported", "int", true), ("printed", "int", true), ("shared", "int", true)]),
        ("coAuthoring", "DAILY", [("date", "date", false), ("sessions", "int", true), ("peakParticipants", "int", true)]),
        ("storagePerUser", "PER_USER", [("user", "user", false), ("documents", "int", false), ("storageUsed", "bytes", true)]),

        // Contract 10.3 (P-OFFICE-12). No `mobility` column: BlueOffice has no mobile app.
        ("adoption", "PER_USER", [("user", "user", false), ("contentCollaboration", "int", true), ("lastActivityDate", "date", false)]),
    ];

    /// <summary>Audit actions as the contract names them (section 11 <c>action</c>).</summary>
    private static readonly Dictionary<AuditAction, string> ActionNames = new()
    {
        [AuditAction.Open] = "document.open",
        [AuditAction.Edit] = "document.edit",
        [AuditAction.Export] = "document.export",
        [AuditAction.Print] = "document.print",
        [AuditAction.Download] = "document.download",
        [AuditAction.Upload] = "document.upload",
        [AuditAction.Share] = "document.share",
        [AuditAction.Restore] = "document.restore",
        [AuditAction.Rename] = "document.rename",
        [AuditAction.Delete] = "document.delete",
        [AuditAction.AdminSettings] = "settings.update",
        [AuditAction.AdminUser] = "user.update",
        [AuditAction.Offboard] = "user.offboard",
    };

    /// <summary>Maps the routes on the contract's group.</summary>
    public static void MapBlueAdminReports(this RouteGroupBuilder g)
    {
        g.MapGet("/reports", (HttpContext ctx) =>
        {
            var t = Texts(ctx);
            return BlueAdminContract.Ok(new { items = Reports.Select(r => Describe(r, t)) });
        });
        g.MapGet("/reports/{name}", ReportAsync);
        g.MapGet("/audit", AuditAsync);
    }

    private static object Describe((string Name, string Kind, (string Key, string Type, bool Chart)[] Columns) r, Func<string, string> t) => new
    {
        name = r.Name,
        titleKey = $"office.rep.{r.Name}",
        title = t($"office.rep.{r.Name}"),
        descriptionKey = $"office.rep.{r.Name}.help",
        description = t($"office.rep.{r.Name}.help"),
        kind = r.Kind,
        periods = PeriodsOf(r.Name),
        columns = Columns(r, t),
    };

    private static List<object> Columns((string Name, string Kind, (string Key, string Type, bool Chart)[] Columns) r, Func<string, string> t) =>
        [.. r.Columns.Select(c => (object)new { key = c.Key, type = c.Type, labelKey = $"office.rep.col.{c.Key}", label = t($"office.rep.col.{c.Key}"), chart = c.Chart })];

    private static async Task<IResult> ReportAsync(string name, string? period, int? top, string? cursor, HttpContext ctx, BlueOfficeDbContext db, CancellationToken ct)
    {
        var report = Reports.FirstOrDefault(r => r.Name == name);
        if (report.Name is null)
        {
            throw BlueAdminException.NotFound("report_not_found");
        }

        period ??= "D7";
        if (!PeriodsOf(name).Contains(period))
        {
            throw BlueAdminException.BadRequest("period_unsupported");
        }

        var days = int.Parse(period[1..], CultureInfo.InvariantCulture);
        var to = DateTime.UtcNow.Date.AddDays(-1);
        var from = to.AddDays(-(days - 1));
        var end = to.AddDays(1);
        var t = Texts(ctx);
        var csv = ctx.Request.Headers.Accept.ToString().Contains("text/csv", StringComparison.OrdinalIgnoreCase);
        List<Dictionary<string, object?>> rows;
        string? next = null;

        if (report.Kind == "DAILY")
        {
            var dates = Enumerable.Range(0, days).Select(i => from.AddDays(i)).ToList();
            rows = name switch
            {
                "activeUsers" => await ActiveUsersAsync(db, dates, from, end, ct),
                "documentActivity" => await ActivityAsync(db, dates, from, end, ct),
                _ => await CoAuthoringAsync(db, dates, from, end, ct),
            };
        }
        else
        {
            var all = name == "adoption" ? await AdoptionAsync(db, from, end, ct) : await StoragePerUserAsync(db, ct);
            if (csv)
            {
                rows = all;
            }
            else
            {
                var offset = 0;
                if (cursor is not null && (!int.TryParse(cursor, NumberStyles.None, CultureInfo.InvariantCulture, out offset) || offset > all.Count))
                {
                    throw BlueAdminException.BadRequest("cursor_invalid");
                }

                var take = Math.Clamp(top ?? 100, 1, 500);
                rows = [.. all.Skip(offset).Take(take)];
                next = offset + take < all.Count ? (offset + take).ToString(CultureInfo.InvariantCulture) : null;
            }
        }

        if (csv)
        {
            return Results.File(Csv(report.Columns, rows, t), "text/csv; charset=utf-8", $"{name}-{period}.csv");
        }

        return BlueAdminContract.Ok(new
        {
            name,
            period,
            from = from.ToString("yyyy-MM-dd", CultureInfo.InvariantCulture),
            to = to.ToString("yyyy-MM-dd", CultureInfo.InvariantCulture),
            generatedAt = DateTime.UtcNow,
            columns = Columns(report, t),
            rows,
            nextCursor = next,
        });
    }

    private static string Day(DateTime d) => d.ToString("yyyy-MM-dd", CultureInfo.InvariantCulture);

    private static async Task<List<Dictionary<string, object?>>> ActiveUsersAsync(BlueOfficeDbContext db, List<DateTime> dates, DateTime from, DateTime end, CancellationToken ct)
    {
        var people = await db.AuditEntries.Where(a => a.At >= from && a.At < end && a.ResourceKind != ResourceKind.User && a.ResourceKind != ResourceKind.Tenant)
            .Select(a => new { a.At, a.Actor }).ToListAsync(ct);
        var perDay = people.GroupBy(a => a.At.Date).ToDictionary(g => g.Key, g => g.Select(a => a.Actor).Distinct(StringComparer.Ordinal).Count());
        return [.. dates.Select(d => new Dictionary<string, object?> { ["date"] = Day(d), ["activeUsers"] = perDay.GetValueOrDefault(d) })];
    }

    private static async Task<List<Dictionary<string, object?>>> ActivityAsync(BlueOfficeDbContext db, List<DateTime> dates, DateTime from, DateTime end, CancellationToken ct)
    {
        var entries = await db.AuditEntries.Where(a => a.At >= from && a.At < end).Select(a => new { a.At, a.Action }).ToListAsync(ct);
        var counts = entries.GroupBy(a => (a.At.Date, a.Action)).ToDictionary(g => g.Key, g => g.Count());
        int C(DateTime d, AuditAction a) => counts.GetValueOrDefault((d, a));
        return
        [
            .. dates.Select(d => new Dictionary<string, object?>
            {
                ["date"] = Day(d),
                ["opened"] = C(d, AuditAction.Open),
                ["edited"] = C(d, AuditAction.Edit),
                ["exported"] = C(d, AuditAction.Export) + C(d, AuditAction.Download),
                ["printed"] = C(d, AuditAction.Print),
                ["shared"] = C(d, AuditAction.Share),
            }),
        ];
    }

    private static async Task<List<Dictionary<string, object?>>> CoAuthoringAsync(BlueOfficeDbContext db, List<DateTime> dates, DateTime from, DateTime end, CancellationToken ct)
    {
        var sessions = await db.CollabSessions.Where(s => s.StartedAt >= from && s.StartedAt < end).Select(s => new { s.StartedAt, s.PeakParticipants }).ToListAsync(ct);
        var perDay = sessions.GroupBy(s => s.StartedAt.Date).ToDictionary(g => g.Key, g => (Count: g.Count(), Peak: g.Max(s => s.PeakParticipants)));
        return
        [
            .. dates.Select(d => new Dictionary<string, object?>
            {
                ["date"] = Day(d),
                ["sessions"] = perDay.TryGetValue(d, out var x) ? x.Count : 0,
                ["peakParticipants"] = perDay.TryGetValue(d, out var y) ? y.Peak : 0,
            }),
        ];
    }

    private static async Task<List<Dictionary<string, object?>>> StoragePerUserAsync(BlueOfficeDbContext db, CancellationToken ct)
    {
        var users = await db.Users.Where(u => u.DeletedAt == null).Select(u => new { u.Id, u.Subject, u.DisplayName, u.Email }).ToListAsync(ct);
        var files = await db.Files.Where(f => !f.IsDeleted).GroupBy(f => f.OwnerId).Select(g => new { Owner = g.Key, Count = g.Count() }).ToListAsync(ct);
        var bytes = await db.FileVersions.Join(db.Files.Where(f => !f.IsDeleted), v => v.FileId, f => f.Id, (v, f) => new { f.OwnerId, v.Size })
            .GroupBy(x => x.OwnerId).Select(g => new { Owner = g.Key, Bytes = g.Sum(x => x.Size) }).ToListAsync(ct);
        var count = files.ToDictionary(x => x.Owner, x => x.Count);
        var size = bytes.ToDictionary(x => x.Owner, x => x.Bytes);
        return
        [
            .. users.Select(u => new
            {
                u,
                Bytes = size.GetValueOrDefault(u.Id),
            }).OrderByDescending(x => x.Bytes).ThenBy(x => x.u.Subject, StringComparer.Ordinal).Select(x => new Dictionary<string, object?>
            {
                ["user"] = new UserRef(x.u.Subject, x.u.DisplayName, x.u.Email),
                ["documents"] = count.GetValueOrDefault(x.u.Id),
                ["storageUsed"] = x.Bytes,
            }),
        ];
    }

    /// <summary>
    /// Days in [from, end) on which each person edited or commented on a document: a saved change to a document
    /// (<see cref="AuditAction.Edit"/>; comments live in the document, so adding one is saved as a change), by
    /// themselves or in a co-authoring room (whose save names every editor). Only people with at least one day.
    /// </summary>
    private static async Task<List<Dictionary<string, object?>>> AdoptionAsync(BlueOfficeDbContext db, DateTime from, DateTime end, CancellationToken ct)
    {
        var edits = await db.AuditEntries.Where(a => a.At >= from && a.At < end && a.Action == AuditAction.Edit)
            .Select(a => new { a.At, a.Actor, a.ActorName }).ToListAsync(ct);
        var days = new Dictionary<string, HashSet<DateTime>>(StringComparer.Ordinal);
        var names = new Dictionary<string, string?>(StringComparer.Ordinal);
        foreach (var e in edits)
        {
            // A co-authoring room records every editor as "id1,id2,…" (CollabRoom); share links ("link:…") are no one.
            foreach (var actor in e.Actor.Split(',', StringSplitOptions.RemoveEmptyEntries | StringSplitOptions.TrimEntries))
            {
                if (actor.StartsWith("link:", StringComparison.Ordinal))
                {
                    continue;
                }

                if (!days.TryGetValue(actor, out var set))
                {
                    days[actor] = set = [];
                }

                set.Add(e.At.Date);
                names.TryAdd(actor, e.ActorName is { } n && !n.Contains(',', StringComparison.Ordinal) ? n : null);
            }
        }

        // Actors are local user ids or (host sessions) BlueID subjects: report each person once, by subject.
        var guids = days.Keys.Select(k => Guid.TryParse(k, out var g) ? g : (Guid?)null).OfType<Guid>().ToList();
        var subjects = days.Keys.ToList();
        var users = await db.Users.Where(u => guids.Contains(u.Id) || subjects.Contains(u.Subject))
            .Select(u => new { u.Id, u.Subject, u.DisplayName, u.Email }).ToListAsync(ct);
        var byId = users.ToDictionary(u => u.Id.ToString(), u => u);
        var bySubject = users.GroupBy(u => u.Subject, StringComparer.Ordinal).ToDictionary(g => g.Key, g => g.First(), StringComparer.Ordinal);
        var people = new Dictionary<string, (UserRef User, HashSet<DateTime> Days)>(StringComparer.Ordinal);
        foreach (var (actor, set) in days)
        {
            var u = byId.GetValueOrDefault(actor) ?? bySubject.GetValueOrDefault(actor);
            var user = u is null ? new UserRef(actor, names.GetValueOrDefault(actor)) : new UserRef(u.Subject, u.DisplayName, u.Email);
            if (people.TryGetValue(user.Id, out var known))
            {
                known.Days.UnionWith(set);
            }
            else
            {
                people[user.Id] = (user, [.. set]);
            }
        }

        return
        [
            .. people.Values.OrderByDescending(p => p.Days.Count).ThenBy(p => p.User.Id, StringComparer.Ordinal).Select(p => new Dictionary<string, object?>
            {
                ["user"] = p.User,
                ["contentCollaboration"] = p.Days.Count,
                ["lastActivityDate"] = Day(p.Days.Max()),
            }),
        ];
    }

    private static byte[] Csv((string Key, string Type, bool Chart)[] columns, List<Dictionary<string, object?>> rows, Func<string, string> t)
    {
        var sb = new StringBuilder();
        sb.AppendJoin(',', columns.Select(c => Quote(t($"office.rep.col.{c.Key}")))).Append("\r\n");
        foreach (var row in rows)
        {
            sb.AppendJoin(',', columns.Select(c => Quote(row.GetValueOrDefault(c.Key) switch
            {
                UserRef u => u.UserPrincipalName ?? u.Id,
                IFormattable f => f.ToString(null, CultureInfo.InvariantCulture),
                var o => o?.ToString() ?? "",
            }))).Append("\r\n");
        }

        return [.. Encoding.UTF8.GetPreamble(), .. Encoding.UTF8.GetBytes(sb.ToString())];

        static string Quote(string s) => s.IndexOfAny([',', '"', '\r', '\n']) >= 0 ? "\"" + s.Replace("\"", "\"\"", StringComparison.Ordinal) + "\"" : s;
    }

    private static async Task<IResult> AuditAsync(
        string? from, string? to, string? actor, string? action, string? target, string? q, int? top, string? cursor,
        HttpContext ctx, BlueOfficeDbContext db, CancellationToken ct)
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

        if (errors.Count > 0)
        {
            throw BlueAdminException.Validation(errors);
        }

        if (e < f || e - f > TimeSpan.FromDays(90))
        {
            throw BlueAdminException.BadRequest("range_too_large");
        }

        long? before = null;
        if (cursor is not null)
        {
            before = long.TryParse(cursor, NumberStyles.None, CultureInfo.InvariantCulture, out var c) ? c : throw BlueAdminException.BadRequest("cursor_invalid");
        }

        var start = f.UtcDateTime;
        var end = e.UtcDateTime;
        var query = db.AuditEntries.Where(a => a.At >= start && a.At < end);
        if (before is { } b)
        {
            query = query.Where(a => a.Id < b);
        }

        if (actor is { Length: > 0 })
        {
            // Guids are converted in memory: the database's text form of a Guid need not match .NET's.
            var local = (await db.Users.Where(u => u.Subject == actor).Select(u => (Guid?)u.Id).FirstOrDefaultAsync(ct))?.ToString();
            query = query.Where(a => a.Actor == actor || (local != null && a.Actor == local));
        }

        if (action is { Length: > 0 })
        {
            var kinds = ActionNames.Where(x => x.Value == action).Select(x => x.Key).ToList();
            query = query.Where(a => kinds.Contains(a.Action));
        }

        if (target is { Length: > 0 })
        {
            query = query.Where(a => a.ResourceId == target);
        }

        if (q is { Length: > 0 })
        {
            var actions = ActionNames.Where(x => x.Value.Contains(q, StringComparison.OrdinalIgnoreCase)).Select(x => x.Key).ToList();
            var names = (await db.Files.Where(x => x.Name.Contains(q)).Select(x => x.Id).Take(1000).ToListAsync(ct)).Select(x => x.ToString()).ToList();
            query = query.Where(a => (a.ActorName != null && a.ActorName.Contains(q)) || (a.Detail != null && a.Detail.Contains(q))
                || actions.Contains(a.Action) || names.Contains(a.ResourceId));
        }

        var take = Math.Clamp(top ?? 100, 1, 500);
        var page = await query.OrderByDescending(a => a.Id).Take(take + 1).ToListAsync(ct);
        var more = page.Count > take;
        page = [.. page.Take(take)];

        // People and documents named in the page.
        var userIds = page.Select(a => Guid.TryParse(a.Actor, out var g) ? g : (Guid?)null).OfType<Guid>().ToList();
        var subjects = page.Where(a => a.ResourceKind == ResourceKind.User).Select(a => a.ResourceId).Concat(page.Select(a => a.Actor)).Distinct().ToList();
        var people = await db.Users.Where(u => userIds.Contains(u.Id) || subjects.Contains(u.Subject)).Select(u => new { u.Id, u.Subject, u.DisplayName }).ToListAsync(ct);
        var byId = people.ToDictionary(u => u.Id.ToString(), u => (u.Subject, u.DisplayName));
        var bySub = people.GroupBy(u => u.Subject).ToDictionary(g => g.Key, g => g.First().DisplayName);
        var fileIds = page.Where(a => a.ResourceKind == ResourceKind.File).Select(a => Guid.TryParse(a.ResourceId, out var g) ? g : Guid.Empty).ToList();
        var folderIds = page.Where(a => a.ResourceKind == ResourceKind.Folder).Select(a => Guid.TryParse(a.ResourceId, out var g) ? g : Guid.Empty).ToList();
        var fileNames = await db.Files.Where(x => fileIds.Contains(x.Id)).ToDictionaryAsync(x => x.Id.ToString(), x => x.Name, ct);
        var folderNames = await db.Folders.Where(x => folderIds.Contains(x.Id)).ToDictionaryAsync(x => x.Id.ToString(), x => x.Name, ct);
        var lang = BlueAdminText.Language(ctx);

        var items = page.Select(a =>
        {
            var (actorId, actorName) = byId.TryGetValue(a.Actor, out var p) ? (p.Subject, p.DisplayName) : (a.Actor, a.ActorName ?? bySub.GetValueOrDefault(a.Actor));
            var name = ActionNames.GetValueOrDefault(a.Action, a.Action.ToString().ToLowerInvariant());
            var details = new Dictionary<string, string>();
            if (a.Detail is { Length: > 0 })
            {
                details["detail"] = a.Detail;
            }

            if (a.Host != "local")
            {
                details["host"] = a.Host;
            }

            return new
            {
                id = "a_" + a.Id.ToString(CultureInfo.InvariantCulture),
                occurredAt = DateTime.SpecifyKind(a.At, DateTimeKind.Utc),
                actor = new { type = actorId.Length == 0 ? "system" : "user", id = actorId, displayName = actorName },
                action = name,
                actionLabel = BlueAdminText.Get("office.audit." + name, lang),
                target = a.ResourceKind switch
                {
                    ResourceKind.File => new { type = "file", id = a.ResourceId, displayName = fileNames.GetValueOrDefault(a.ResourceId) },
                    ResourceKind.Folder => new { type = "folder", id = a.ResourceId, displayName = folderNames.GetValueOrDefault(a.ResourceId) },
                    ResourceKind.User => new { type = "user", id = a.ResourceId, displayName = bySub.GetValueOrDefault(a.ResourceId) },
                    _ => new { type = "tenant", id = a.ResourceId, displayName = (string?)null },
                },
                result = "SUCCESS",
                ip = a.IpAddress,
                details,
            };
        }).ToList();
        return BlueAdminContract.Ok(new { items, nextCursor = more ? page[^1].Id.ToString(CultureInfo.InvariantCulture) : null });
    }

    private static Func<string, string> Texts(HttpContext ctx)
    {
        var lang = BlueAdminText.Language(ctx);
        return key => BlueAdminText.Get(key, lang);
    }
}
