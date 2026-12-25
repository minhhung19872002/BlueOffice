namespace BlueOffice.Api.BlueAdmin;

/// <summary>
/// Displayed strings of the admin contract (section 3.2): stable key → English and Vietnamese. BlueAdmin sends <c>en</c> or
/// <c>vi</c> in <c>Accept-Language</c>; anything else is answered in English.
/// </summary>
public static class BlueAdminText
{
    private static readonly Dictionary<string, (string En, string Vi)> Texts = new(StringComparer.Ordinal)
    {
        ["error.unauthorized"] = ("Missing or invalid token.", "Thiếu thẻ hoặc thẻ không hợp lệ."),
        ["error.insufficient_scope"] = ("The token does not allow this call.", "Thẻ không cho phép lời gọi này."),
        ["error.forbidden"] = ("You do not administer BlueOffice in this organization.", "Bạn không quản trị BlueOffice của tổ chức này."),
        ["error.support_session_read_only"] = ("Support sessions cannot change anything.", "Phiên hỗ trợ không được thay đổi dữ liệu."),
        ["error.if_match_required"] = ("If-Match is required.", "Cần tiêu đề If-Match."),
        ["error.etag_mismatch"] = ("The data changed in the meantime; reload and try again.", "Dữ liệu đã thay đổi; tải lại rồi thử lại."),
        ["error.validation_failed"] = ("Some values are not valid.", "Một số giá trị không hợp lệ."),
        ["error.user_not_found"] = ("User not found.", "Không tìm thấy người dùng."),
        ["error.operation_not_found"] = ("Operation not found.", "Không tìm thấy thao tác."),
        ["error.report_not_found"] = ("Report not found.", "Không tìm thấy báo cáo."),
        ["error.step_not_found"] = ("Unknown offboarding step.", "Không có bước nghỉ việc này."),
        ["error.not_found"] = ("Not found.", "Không tìm thấy."),
        ["error.conflict"] = ("Conflict.", "Xung đột."),
        ["error.period_unsupported"] = ("This period is not supported.", "Không hỗ trợ kỳ này."),
        ["error.range_too_large"] = ("At most 90 days at a time.", "Tối đa 90 ngày một lần hỏi."),
        ["error.cursor_invalid"] = ("Invalid cursor.", "Con trỏ không hợp lệ."),

        ["office.link.adminCenter"] = ("Open BlueOffice", "Mở BlueOffice"),

        ["office.summary.activeUsers"] = ("Active users (30 days)", "Người dùng hoạt động (30 ngày)"),
        ["office.summary.documents"] = ("Documents", "Tài liệu"),
        ["office.summary.storageUsed"] = ("Storage used", "Dung lượng đã dùng"),
        ["office.summary.openSessions"] = ("Documents open now", "Tài liệu đang mở"),

        ["office.action.untrustedAddins"] = ("Unverified add-ins are available", "Có add-in chưa được xác minh"),
        ["office.action.untrustedAddins.help"] = ("People can install add-ins the organization has not marked as trusted.", "Người dùng cài được add-in tổ chức chưa đánh dấu tin cậy."),
        ["office.action.leaverDocuments"] = ("Documents owned by disabled or deleted people", "Tài liệu của người đã bị khoá hoặc xoá"),
        ["office.action.leaverDocuments.help"] = ("Transfer them with offboarding so they are not lost.", "Chuyển chúng bằng bước nghỉ việc để không bị mất."),
        ["office.action.anyoneLinks"] = ("Links anyone can open", "Liên kết ai cũng mở được"),
        ["office.action.anyoneLinks.help"] = ("Documents are shared with links that need no sign-in.", "Có tài liệu chia sẻ bằng liên kết không cần đăng nhập."),
        ["office.action.noTimestamp"] = ("Signatures have no trusted time stamp", "Chữ ký số chưa có dấu thời gian tin cậy"),
        ["office.action.noTimestamp.help"] = ("Set a time-stamping authority so signatures stay verifiable after certificates expire.", "Đặt máy chủ dấu thời gian để chữ ký vẫn kiểm được sau khi chứng thư hết hạn."),

        ["office.health.api"] = ("BlueOffice service", "Dịch vụ BlueOffice"),
        ["office.health.database"] = ("Database", "Cơ sở dữ liệu"),
        ["office.health.storage"] = ("Document storage", "Kho tài liệu"),
        ["office.health.coordination"] = ("Coordination between servers", "Điều phối giữa các máy chủ"),
        ["office.health.coAuthoring"] = ("Co-authoring", "Soạn chung"),

        ["office.set.section.addins"] = ("Add-ins", "Add-in"),
        ["office.set.section.macros"] = ("Macros and scripts", "Macro và script"),
        ["office.set.section.signing"] = ("Digital signatures", "Chữ ký số"),
        ["office.set.section.sharing"] = ("External collaboration", "Cộng tác bên ngoài"),
        ["office.set.section.formats"] = ("Default formats", "Định dạng mặc định"),
        ["office.set.addins"] = ("Add-ins people can use", "Add-in người dùng được dùng"),
        ["office.set.addins.help"] = ("From the organization's add-in catalogue.", "Lấy từ danh mục add-in của tổ chức."),
        ["office.set.addins.ALL"] = ("All published add-ins", "Mọi add-in đã phát hành"),
        ["office.set.addins.TRUSTED_ONLY"] = ("Trusted add-ins only", "Chỉ add-in tin cậy"),
        ["office.set.addins.NONE"] = ("None", "Không"),
        ["office.set.vbaMacros"] = ("Documents with VBA macros", "Tài liệu có macro VBA"),
        ["office.set.vbaMacros.help"] = ("BlueOffice never runs VBA; it can keep the macros or refuse such files.", "BlueOffice không bao giờ chạy VBA; có thể giữ macro hoặc từ chối tệp loại này."),
        ["office.set.vbaMacros.KEEP"] = ("Open and keep the macros", "Mở và giữ nguyên macro"),
        ["office.set.vbaMacros.BLOCK_UPLOAD"] = ("Refuse macro-enabled files", "Từ chối tệp có macro"),
        ["office.set.blueScript"] = ("BlueScript", "BlueScript"),
        ["office.set.blueScript.help"] = ("Scripts that automate documents, in the apps and on a schedule on the server.", "Script tự động hoá tài liệu, trong ứng dụng và chạy theo lịch trên máy chủ."),
        ["office.set.blueScript.ALLOWED"] = ("Allowed", "Cho phép"),
        ["office.set.blueScript.NO_SCHEDULES"] = ("In the apps only (no scheduled runs)", "Chỉ trong ứng dụng (không chạy theo lịch)"),
        ["office.set.blueScript.DISABLED"] = ("Disabled", "Tắt"),
        ["office.set.digitalSignatures"] = ("Digital signatures", "Ký số"),
        ["office.set.digitalSignatures.help"] = ("Signing PDF documents and documents of the three apps (PAdES, XAdES).", "Ký tài liệu PDF và tài liệu của ba ứng dụng (PAdES, XAdES)."),
        ["office.set.digitalSignatures.ALLOWED"] = ("Allowed", "Cho phép"),
        ["office.set.digitalSignatures.DISABLED"] = ("Disabled", "Tắt"),
        ["office.set.signatureTimestampUrl"] = ("Time-stamping authority", "Máy chủ dấu thời gian"),
        ["office.set.signatureTimestampUrl.help"] = ("RFC 3161 address used when signing; empty for none.", "Địa chỉ RFC 3161 dùng khi ký; để trống nếu không dùng."),
        ["office.set.externalSharing"] = ("Share links", "Liên kết chia sẻ"),
        ["office.set.externalSharing.help"] = ("Who can open a document through a link.", "Ai mở được tài liệu qua liên kết."),
        ["office.set.externalSharing.ANYONE"] = ("Anyone with the link", "Bất kỳ ai có liên kết"),
        ["office.set.externalSharing.ORG_ONLY"] = ("People in the organization", "Người trong tổ chức"),
        ["office.set.externalSharing.DISABLED"] = ("No links", "Không cho tạo liên kết"),
        ["office.set.linkMaxDays"] = ("Longest life of a link (days)", "Thời hạn tối đa của liên kết (ngày)"),
        ["office.set.linkMaxDays.help"] = ("0 means no limit.", "0 là không giới hạn."),
        ["office.set.defaultDocFormat"] = ("Format of new documents", "Định dạng tài liệu mới"),
        ["office.set.defaultDocFormat.help"] = ("Used by BlueDoc for new files.", "BlueDoc dùng khi tạo tệp mới."),
        ["office.set.defaultDocFormat.DOCX"] = (".docx (compatible with Microsoft Word)", ".docx (tương thích định dạng Microsoft Word)"),
        ["office.set.defaultDocFormat.ODT"] = ("OpenDocument text (.odt)", "Văn bản OpenDocument (.odt)"),
        ["office.set.defaultSheetFormat"] = ("Format of new workbooks", "Định dạng bảng tính mới"),
        ["office.set.defaultSheetFormat.help"] = ("Used by BlueSheet for new files.", "BlueSheet dùng khi tạo tệp mới."),
        ["office.set.defaultSheetFormat.XLSX"] = (".xlsx (compatible with Microsoft Excel)", ".xlsx (tương thích định dạng Microsoft Excel)"),
        ["office.set.defaultSheetFormat.ODS"] = ("OpenDocument spreadsheet (.ods)", "Bảng tính OpenDocument (.ods)"),
        ["office.set.defaultSlideFormat"] = ("Format of new presentations", "Định dạng bản trình chiếu mới"),
        ["office.set.defaultSlideFormat.help"] = ("Used by BlueSlide for new files.", "BlueSlide dùng khi tạo tệp mới."),
        ["office.set.defaultSlideFormat.PPTX"] = (".pptx (compatible with Microsoft PowerPoint)", ".pptx (tương thích định dạng Microsoft PowerPoint)"),
        ["office.set.defaultSlideFormat.ODP"] = ("OpenDocument presentation (.odp)", "Trình chiếu OpenDocument (.odp)"),

        ["office.card.title"] = ("BlueOffice", "BlueOffice"),
        ["office.card.group.access"] = ("Access", "Quyền dùng"),
        ["office.card.group.documents"] = ("Documents", "Tài liệu"),
        ["office.card.group.activity"] = ("Activity", "Hoạt động"),
        ["office.card.state.PENDING"] = ("Not signed in yet", "Chưa đăng nhập lần nào"),
        ["office.card.state.PROVISIONED"] = ("Active", "Đang dùng"),
        ["office.card.state.NOT_LICENSED"] = ("No BlueOffice licence", "Chưa có giấy phép BlueOffice"),
        ["office.card.state.DISABLED"] = ("Blocked", "Bị chặn"),
        ["office.card.state.DELETED"] = ("Deleted", "Đã xoá"),
        ["office.card.officeAccess"] = ("Can use BlueOffice", "Được dùng BlueOffice"),
        ["office.card.officeAccess.help"] = ("Turning this off closes the person's open documents at once.", "Tắt thì các tài liệu người này đang mở bị đóng ngay."),
        ["office.card.documents"] = ("Documents owned", "Tài liệu sở hữu"),
        ["office.card.storageUsed"] = ("Storage used", "Dung lượng đã dùng"),
        ["office.card.sharingLinks"] = ("Active share links", "Liên kết chia sẻ đang hiệu lực"),
        ["office.card.openSessions"] = ("Documents open now", "Tài liệu đang mở"),
        ["office.card.lastActivity"] = ("Last activity", "Hoạt động gần nhất"),
        ["office.card.addins"] = ("Installed add-ins", "Add-in đã cài"),
        ["office.card.scheduledScripts"] = ("Scheduled scripts", "Script chạy theo lịch"),
        ["office.prov.waitingForSignIn"] = ("BlueOffice is ready the first time the person signs in.", "BlueOffice sẵn sàng khi người này đăng nhập lần đầu."),
        ["office.prov.blocked"] = ("Blocked by an administrator.", "Bị quản trị viên chặn."),

        ["office.off.transferDocuments"] = ("Transfer documents", "Chuyển tài liệu"),
        ["office.off.transferDocuments.help"] = ("Documents and folders the person owns go to a folder of the chosen person; shares stay.", "Tài liệu và thư mục người này sở hữu chuyển vào một thư mục của người được chọn; chia sẻ giữ nguyên."),
        ["office.off.transferDocuments.count"] = ("Now: {0} documents, {1} folders.", "Hiện có: {0} tài liệu, {1} thư mục."),
        ["office.off.nothingToTransfer"] = ("The person owns no documents.", "Người này không sở hữu tài liệu nào."),
        ["office.off.transferTo"] = ("Transfer to", "Chuyển cho"),
        ["office.off.revokeSessions"] = ("Sign out of BlueOffice", "Đăng xuất khỏi BlueOffice"),
        ["office.off.revokeSessions.help"] = ("Open documents are closed and every current sign-in is refused.", "Tài liệu đang mở bị đóng, mọi phiên đăng nhập hiện có bị từ chối."),
        ["office.off.revokeSharingLinks"] = ("Delete share links", "Xoá liên kết chia sẻ"),
        ["office.off.revokeSharingLinks.help"] = ("Links the person created stop working.", "Liên kết người này tạo không dùng được nữa."),
        ["office.off.stopScheduledScripts"] = ("Stop scheduled scripts", "Dừng script chạy theo lịch"),
        ["office.off.stopScheduledScripts.help"] = ("Scripts the person scheduled no longer run.", "Script người này hẹn giờ không chạy nữa."),
        ["office.off.removeAddins"] = ("Remove add-ins", "Gỡ add-in"),
        ["office.off.removeAddins.help"] = ("Add-ins the person installed and their permissions are removed.", "Gỡ add-in người này đã cài và quyền đã cấp."),
        ["office.off.blockAccess"] = ("Block BlueOffice", "Chặn dùng BlueOffice"),
        ["office.off.blockAccess.help"] = ("The person cannot open BlueOffice any more, even with a licence.", "Người này không mở được BlueOffice nữa, kể cả khi còn giấy phép."),
        ["office.off.err.transferToRequired"] = ("Choose who receives the documents.", "Chọn người nhận tài liệu."),
        ["office.off.err.targetUnknown"] = ("The receiver has never signed in to BlueOffice.", "Người nhận chưa đăng nhập BlueOffice lần nào."),
        ["office.off.err.targetSelf"] = ("The receiver must be someone else.", "Người nhận phải là người khác."),

        ["office.rep.activeUsers"] = ("Active users", "Người dùng hoạt động"),
        ["office.rep.activeUsers.help"] = ("People who opened or changed documents each day.", "Số người mở hoặc sửa tài liệu mỗi ngày."),
        ["office.rep.documentActivity"] = ("Document activity", "Hoạt động tài liệu"),
        ["office.rep.documentActivity.help"] = ("Documents opened, edited, exported, printed and shared each day.", "Tài liệu được mở, sửa, xuất, in và chia sẻ mỗi ngày."),
        ["office.rep.coAuthoring"] = ("Co-authoring", "Soạn chung"),
        ["office.rep.coAuthoring.help"] = ("Co-authoring sessions started each day and their largest number of people.", "Số phiên soạn chung bắt đầu mỗi ngày và số người đông nhất."),
        ["office.rep.storagePerUser"] = ("Storage per user", "Dung lượng theo người"),
        ["office.rep.storagePerUser.help"] = ("Documents each person owns.", "Tài liệu mỗi người sở hữu."),
        ["office.area.doc"] = ("BlueDoc – documents", "BlueDoc – Soạn thảo văn bản"),
        ["office.area.sheet"] = ("BlueSheet – spreadsheets", "BlueSheet – Bảng tính"),
        ["office.area.slide"] = ("BlueSlide – presentations", "BlueSlide – Trình chiếu"),
        ["office.area.other"] = ("Other", "Khác"),

        ["office.rep.adoption"] = ("Adoption", "Mức độ sử dụng"),
        ["office.rep.adoption.help"] = ("Days on which each person edited or commented on a document.", "Số ngày mỗi người sửa hoặc nhận xét tài liệu."),
        ["office.rep.col.contentCollaboration"] = ("Content collaboration (days)", "Cộng tác nội dung (ngày)"),
        ["office.rep.col.lastActivityDate"] = ("Last activity (UTC)", "Hoạt động gần nhất (UTC)"),
        ["office.rep.col.date"] = ("Date", "Ngày"),
        ["office.rep.col.activeUsers"] = ("Active users", "Người hoạt động"),
        ["office.rep.col.opened"] = ("Opened", "Đã mở"),
        ["office.rep.col.edited"] = ("Edited", "Đã sửa"),
        ["office.rep.col.exported"] = ("Exported", "Đã xuất"),
        ["office.rep.col.printed"] = ("Printed", "Đã in"),
        ["office.rep.col.shared"] = ("Shared", "Đã chia sẻ"),
        ["office.rep.col.sessions"] = ("Sessions", "Số phiên"),
        ["office.rep.col.peakParticipants"] = ("Most people at once", "Đông người nhất"),
        ["office.rep.col.user"] = ("User", "Người dùng"),
        ["office.rep.col.documents"] = ("Documents", "Tài liệu"),
        ["office.rep.col.storageUsed"] = ("Storage used", "Dung lượng"),

        ["office.audit.document.open"] = ("Opened a document", "Mở tài liệu"),
        ["office.audit.document.edit"] = ("Saved a document", "Lưu tài liệu"),
        ["office.audit.document.export"] = ("Exported a document", "Xuất tài liệu"),
        ["office.audit.document.print"] = ("Printed a document", "In tài liệu"),
        ["office.audit.document.download"] = ("Downloaded a document", "Tải tài liệu về"),
        ["office.audit.document.upload"] = ("Uploaded a document", "Tải tài liệu lên"),
        ["office.audit.document.share"] = ("Changed sharing", "Đổi chia sẻ"),
        ["office.audit.document.restore"] = ("Restored a version", "Khôi phục phiên bản"),
        ["office.audit.document.rename"] = ("Renamed", "Đổi tên"),
        ["office.audit.document.delete"] = ("Deleted", "Xoá"),
        ["office.audit.settings.update"] = ("Changed an organization setting", "Đổi cài đặt tổ chức"),
        ["office.audit.user.update"] = ("Changed a person's BlueOffice settings", "Đổi cài đặt BlueOffice của một người"),
        ["office.audit.user.offboard"] = ("Ran an offboarding step", "Chạy bước nghỉ việc"),
    };

    /// <summary><c>vi</c> or <c>en</c> from <c>Accept-Language</c> (first match wins).</summary>
    public static string Language(HttpContext ctx)
    {
        foreach (var part in ctx.Request.Headers.AcceptLanguage.ToString().Split(','))
        {
            var tag = part.Split(';')[0].Trim();
            if (tag.StartsWith("vi", StringComparison.OrdinalIgnoreCase))
            {
                return "vi";
            }

            if (tag.StartsWith("en", StringComparison.OrdinalIgnoreCase))
            {
                return "en";
            }
        }

        return "en";
    }

    /// <summary>The text of a key in a language (the key itself when unknown).</summary>
    public static string Get(string key, string language) =>
        Texts.TryGetValue(key, out var t) ? (language == "vi" ? t.Vi : t.En) : key;

    /// <summary>Every key (tests: every key used has a translation).</summary>
    public static IReadOnlyCollection<string> Keys => Texts.Keys;
}
