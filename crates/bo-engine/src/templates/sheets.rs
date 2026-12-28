//! BlueSheet templates of File › New, made by BlueOffice: a budget, an invoice, a task list, a
//! year calendar, a loan plan and a time sheet. Each is built with the commands of the editor
//! in the language of the user interface, so that what comes out is what a user could have made.

use crate::{EngineError, Result, SheetEngine};
use bo_formula::date::{serial_to_ymd, DateSystem};
use bo_model::sheet::{CellRange, CellRef};
use serde::Serialize;
use serde_json::{json, Value};

/// Template ids, in the order of the gallery (also the file stems of the committed pictures in
/// `assets/templates/sheet/`).
pub const TEMPLATES: &[&str] = &[
    "budget",
    "invoice",
    "tasks",
    "calendar",
    "loan",
    "timesheet",
];

const INK: &str = "1F2A37";
const SOFT: &str = "5B6575";
const LINE: &str = "D5DAE1";
const WHITE: &str = "FFFFFF";

/// The template `id` as `.xlsx`, its texts in Vietnamese (`vi…`) or English; `today` is the
/// serial of the day it is made.
///
/// # Errors
/// There is no such template.
pub fn build(id: &str, lang: &str, today: u32) -> Result<Vec<u8>> {
    let mut t = Sheet::new(lang.starts_with("vi"), today)?;
    match id {
        "budget" => budget(&mut t)?,
        "invoice" => invoice(&mut t)?,
        "tasks" => tasks(&mut t)?,
        "calendar" => calendar(&mut t)?,
        "loan" => loan(&mut t)?,
        "timesheet" => timesheet(&mut t)?,
        _ => return Err(EngineError::Format(format!("no template {id}"))),
    }
    t.engine.save("xlsx", 0)
}

/// `{"cmd":"template","id","lang","today"}` → `{"file"}` (base64); `None` for other commands.
pub(crate) fn command(v: &Value) -> Option<Result<Value>> {
    use base64::Engine as _;
    if v.get("cmd")?.as_str()? != "template" {
        return None;
    }
    let text = |k: &str| v.get(k).and_then(Value::as_str).unwrap_or_default();
    let today = v
        .get("today")
        .and_then(Value::as_u64)
        .and_then(|n| u32::try_from(n).ok())
        .unwrap_or(1);
    Some(
        build(text("id"), text("lang"), today)
            .map(|b| json!({ "file": base64::engine::general_purpose::STANDARD.encode(b) })),
    )
}

/// The sheet being made.
struct Sheet {
    engine: SheetEngine,
    vi: bool,
    today: u32,
}

impl Sheet {
    fn new(vi: bool, today: u32) -> Result<Sheet> {
        let mut engine = SheetEngine::new();
        engine.new_workbook("template.xlsx")?;
        let mut s = Sheet { engine, vi, today };
        s.run(&json!({ "cmd": "setSheetView", "sheet": 0, "gridlines": false }))?;
        s.widths(&[("A:A", 2.0)])?;
        Ok(s)
    }

    fn run(&mut self, cmd: &Value) -> Result<Value> {
        let out = self.engine.exec_json(&cmd.to_string())?;
        serde_json::from_str(&out).map_err(|e| EngineError::Format(e.to_string()))
    }

    /// The text of the user's language.
    fn tr<'a>(&self, en: &'a str, vi: &'a str) -> &'a str {
        if self.vi {
            vi
        } else {
            en
        }
    }

    /// Amounts: whole đồng, else with cents.
    fn money(&self) -> &'static str {
        if self.vi {
            "#,##0"
        } else {
            "#,##0.00"
        }
    }

    /// Dates in the order the language has them.
    fn date(&self) -> &'static str {
        if self.vi {
            "dd/mm/yyyy"
        } else {
            "yyyy-mm-dd"
        }
    }

    /// What is typed into the cells from `at` on, row by row; empty texts leave a cell alone.
    fn put(&mut self, at: &str, rows: &[&[&str]]) -> Result<()> {
        let first = cell(at)?;
        let mut cells = Vec::new();
        for (r, row) in (first.row..).zip(rows) {
            for (c, text) in (first.col..).zip(*row) {
                if !text.is_empty() {
                    cells.push((r, c, (*text).to_owned()));
                }
            }
        }
        self.engine.set_inputs(0, &cells)
    }

    fn format(&mut self, range: &str, patch: &Value) -> Result<()> {
        let range = area(range)?;
        self.run(&json!({ "cmd": "format", "sheet": 0, "range": range, "patch": patch }))?;
        Ok(())
    }

    fn borders(&mut self, range: &str, preset: &str, color: &str) -> Result<()> {
        let range = area(range)?;
        self.run(&json!({ "cmd": "borders", "sheet": 0, "range": range,
            "spec": { "preset": preset, "style": "thin", "color": color } }))?;
        Ok(())
    }

    fn merge(&mut self, range: &str) -> Result<()> {
        let range = area(range)?;
        self.run(&json!({ "cmd": "merge", "sheet": 0, "range": range }))?;
        Ok(())
    }

    /// Column widths in characters (§18.3.1.13 `col`).
    fn widths(&mut self, cols: &[(&str, f64)]) -> Result<()> {
        for (cols, size) in cols {
            let (a, b) = cols.split_once(':').unwrap_or((cols, cols));
            let (first, last) = (cell(&format!("{a}1"))?.col, cell(&format!("{b}1"))?.col);
            self.run(
                &json!({ "cmd": "resize", "sheet": 0, "rows": false, "first": first,
                "last": last, "size": size, "chars": true }),
            )?;
        }
        Ok(())
    }

    /// Height of the rows `first`–`last` (as numbered on the sheet), points.
    fn heights(&mut self, first: u32, last: u32, size: f64) -> Result<()> {
        self.run(
            &json!({ "cmd": "resize", "sheet": 0, "rows": true, "first": first - 1,
            "last": last - 1, "size": size }),
        )?;
        Ok(())
    }

    /// The large heading and the line of explanation under it.
    fn title(&mut self, name: &str, title: &str, hint: &str, accent: &str) -> Result<()> {
        self.engine.rename_sheet(0, name)?;
        self.put("B2", &[&[title], &[hint]])?;
        self.format(
            "B2",
            &json!({ "fontSize": 22, "bold": true, "fontColor": accent }),
        )?;
        self.format("B3", &json!({ "fontColor": SOFT }))?;
        self.heights(2, 2, 32.0)
    }

    /// The row with the names of the columns.
    fn head(&mut self, range: &str, accent: &str) -> Result<()> {
        self.format(
            range,
            &json!({ "bold": true, "fontColor": WHITE, "fillColor": accent, "vAlign": "center" }),
        )?;
        let row = area(range)?.r0 + 1;
        self.heights(row, row, 22.0)
    }

    /// Lines under each row of a block.
    fn ruled(&mut self, range: &str) -> Result<()> {
        self.format(range, &json!({ "vAlign": "center", "fontColor": INK }))?;
        let r = area(range)?;
        for row in r.r0..=r.r1 {
            let line = CellRange::new(CellRef::new(row, r.c0), CellRef::new(row, r.c1));
            self.borders(&line.to_string(), "bottom", LINE)?;
        }
        self.heights(r.r0 + 1, r.r1 + 1, 19.0)
    }

    fn total(&mut self, range: &str, accent: &str) -> Result<()> {
        self.format(range, &json!({ "bold": true, "vAlign": "center" }))?;
        self.borders(range, "top", accent)
    }

    fn rule(&mut self, range: &str, rule: &Value) -> Result<()> {
        let range = area(range)?;
        self.run(&json!({ "cmd": "addCf", "sheet": 0, "range": range, "rule": rule }))?;
        Ok(())
    }

    fn choices(&mut self, range: &str, list: &str) -> Result<()> {
        let range = area(range)?;
        self.run(&json!({ "cmd": "setValidation", "sheet": 0, "range": range,
            "spec": { "kind": "list", "formula1": list, "allowBlank": true } }))?;
        Ok(())
    }

    /// The page: turned or upright, all columns on one page.
    fn page(&mut self, landscape: bool) -> Result<()> {
        let way = if landscape { "landscape" } else { "portrait" };
        self.run(
            &json!({ "cmd": "setPageSetup", "sheet": 0, "orientation": way,
            "fit": [1, 0], "margins": [0.5, 0.5, 0.6, 0.6] }),
        )?;
        Ok(())
    }
}

fn cell(a1: &str) -> Result<CellRef> {
    CellRef::parse(a1).ok_or_else(|| EngineError::Format(format!("bad cell {a1}")))
}

/// A range as the commands take it.
#[derive(Serialize)]
struct Area {
    r0: u32,
    c0: u32,
    r1: u32,
    c1: u32,
}

fn area(a1: &str) -> Result<Area> {
    let r = CellRange::parse(a1).ok_or_else(|| EngineError::Format(format!("bad range {a1}")))?;
    Ok(Area {
        r0: r.first.row,
        c0: r.first.col,
        r1: r.last.row,
        c1: r.last.col,
    })
}

fn budget(t: &mut Sheet) -> Result<()> {
    let accent = "1F7A5C";
    let (name, title, hint) = (
        t.tr("Budget", "Ngân sách").to_owned(),
        t.tr("Monthly budget", "Ngân sách tháng").to_owned(),
        t.tr(
            "Enter what you plan and what you spend; the rest is worked out.",
            "Nhập số dự kiến và số đã chi; phần còn lại được tính sẵn.",
        )
        .to_owned(),
    );
    t.title(&name, &title, &hint, accent)?;
    let head = [
        t.tr("Spending", "Khoản chi"),
        t.tr("Planned", "Dự kiến"),
        t.tr("Actual", "Thực chi"),
        t.tr("Left", "Còn lại"),
        t.tr("Used", "Đã dùng"),
    ];
    t.put("B9", &[&head])?;
    t.put(
        "B5",
        &[
            &[
                t.tr("Income", "Thu nhập"),
                if t.vi { "25000000" } else { "4200" },
            ],
            &[t.tr("Spent", "Đã chi"), "=D20"],
            &[t.tr("Left of the income", "Thu nhập còn lại"), "=C5-C6"],
        ],
    )?;
    let items: [(&str, &str, u32, u32); 10] = [
        ("Housing", "Nhà ở", 1200, 1200),
        ("Electricity and water", "Điện nước", 180, 164),
        ("Food", "Ăn uống", 620, 655),
        ("Transport", "Đi lại", 210, 188),
        ("Health", "Sức khoẻ", 150, 90),
        ("Education", "Học tập", 260, 260),
        ("Clothes", "Quần áo", 120, 75),
        ("Leisure", "Giải trí", 160, 142),
        ("Savings", "Tiết kiệm", 500, 500),
        ("Other", "Khác", 100, 38),
    ];
    for (i, (en, vi, planned, actual)) in (10u32..).zip(items) {
        let scale = if t.vi { 6000 } else { 1 };
        let (p, a) = ((planned * scale).to_string(), (actual * scale).to_string());
        let left = format!("=C{i}-D{i}");
        let used = format!("=IF(C{i}=0,0,D{i}/C{i})");
        t.put(&format!("B{i}"), &[&[t.tr(en, vi), &p, &a, &left, &used]])?;
    }
    t.put(
        "B20",
        &[&[
            t.tr("Total", "Tổng cộng"),
            "=SUM(C10:C19)",
            "=SUM(D10:D19)",
            "=C20-D20",
            "=IF(C20=0,0,D20/C20)",
        ]],
    )?;
    t.widths(&[
        ("B:B", 26.0),
        ("C:E", 14.0),
        ("F:F", 16.0),
        ("G:G", 3.0),
        ("H:N", 9.0),
    ])?;
    t.head("B9:F9", accent)?;
    t.format("C9:F9", &json!({ "hAlign": "right" }))?;
    t.ruled("B10:F19")?;
    t.total("B20:F20", accent)?;
    t.ruled("B5:C7")?;
    t.format("C5:C7", &json!({ "bold": true }))?;
    let money = t.money();
    t.format("C5:C7", &json!({ "numFmt": money }))?;
    t.format("C10:E20", &json!({ "numFmt": money }))?;
    t.format("F10:F20", &json!({ "numFmt": "0%" }))?;
    t.rule("F10:F19", &json!({ "kind": "dataBar", "color": "7CC4A8" }))?;
    let over = json!({ "fontColor": "B42318", "bold": true });
    t.rule(
        "E10:E20",
        &json!({ "kind": "cellIs", "operator": "lessThan", "formula1": "0", "style": over }),
    )?;
    let data = area("B9:D19")?;
    let made = t.run(&json!({ "cmd": "insertChart", "sheet": 0, "range": data,
        "kind": "bar" }))?;
    let index = made.get("index").and_then(Value::as_u64).unwrap_or(0);
    let title = t.tr("Planned and actual", "Dự kiến và thực chi").to_owned();
    t.run(&json!({ "cmd": "editChart", "sheet": 0, "index": index, "title": title }))?;
    t.run(
        &json!({ "cmd": "moveChart", "sheet": 0, "index": index, "from": [4, 7],
        "to": [20, 14] }),
    )?;
    t.page(true)
}

fn invoice(t: &mut Sheet) -> Result<()> {
    let accent = "2456A6";
    let (name, title, hint) = (
        t.tr("Invoice", "Hoá đơn").to_owned(),
        t.tr("Invoice", "Phiếu tính tiền").to_owned(),
        t.tr(
            "Your company · address · telephone",
            "Tên đơn vị · địa chỉ · điện thoại",
        )
        .to_owned(),
    );
    t.title(&name, &title, &hint, accent)?;
    let day = t.today.to_string();
    t.put(
        "B5",
        &[
            &[t.tr("For", "Khách hàng"), "", "", t.tr("Number", "Số"), "1"],
            &[t.tr("Name", "Tên"), "", "", t.tr("Date", "Ngày"), &day],
            &[
                t.tr("Address", "Địa chỉ"),
                "",
                "",
                t.tr("Pay by", "Hạn thanh toán"),
                "=F6+30",
            ],
        ],
    )?;
    let head = [
        t.tr("Item", "Nội dung"),
        t.tr("Unit", "Đơn vị"),
        t.tr("Quantity", "Số lượng"),
        t.tr("Price", "Đơn giá"),
        t.tr("Amount", "Thành tiền"),
    ];
    t.put("B9", &[&head])?;
    let scale = if t.vi { 20000 } else { 1 };
    let items = [
        (
            "Design of the page",
            "Thiết kế trang",
            "hour",
            "giờ",
            12,
            45,
        ),
        ("Printing", "In ấn", "piece", "bản", 200, 2),
        ("Delivery", "Giao hàng", "time", "lần", 1, 30),
    ];
    for (i, (en, vi, unit_en, unit_vi, n, price)) in (10u32..).zip(items) {
        let (n, price) = (n.to_string(), (price * scale).to_string());
        t.put(
            &format!("B{i}"),
            &[&[t.tr(en, vi), t.tr(unit_en, unit_vi), &n, &price]],
        )?;
    }
    for i in 10..22 {
        let amount = format!("=IF(D{i}=\"\",\"\",D{i}*E{i})");
        t.put(&format!("F{i}"), &[&[&amount]])?;
    }
    t.put(
        "E23",
        &[
            &[t.tr("Together", "Cộng"), "=SUM(F10:F21)"],
            &[
                t.tr("Tax rate", "Thuế suất"),
                if t.vi { "8%" } else { "20%" },
            ],
            &[t.tr("Tax", "Tiền thuế"), "=F23*F24"],
            &[t.tr("To pay", "Tổng thanh toán"), "=F23+F25"],
        ],
    )?;
    t.put(
        "B23",
        &[&[t.tr("Account and note", "Tài khoản và ghi chú")]],
    )?;
    t.widths(&[
        ("B:B", 36.0),
        ("C:C", 11.0),
        ("D:D", 12.0),
        ("E:E", 18.0),
        ("F:F", 18.0),
    ])?;
    t.head("B9:F9", accent)?;
    t.format("D9:F9", &json!({ "hAlign": "right" }))?;
    t.ruled("B10:F21")?;
    t.format("B5:B7", &json!({ "fontColor": SOFT }))?;
    t.format("E5:E7", &json!({ "fontColor": SOFT }))?;
    t.format("B5", &json!({ "bold": true, "fontColor": accent }))?;
    t.format("F5:F7", &json!({ "hAlign": "right" }))?;
    let (money, date) = (t.money(), t.date());
    t.format("F6:F7", &json!({ "numFmt": date }))?;
    t.format("E10:F23", &json!({ "numFmt": money }))?;
    t.format("F25:F26", &json!({ "numFmt": money }))?;
    t.format("B23", &json!({ "fontColor": SOFT }))?;
    t.total("E26:F26", accent)?;
    t.format("E26:F26", &json!({ "fontSize": 13, "fontColor": accent }))?;
    t.page(false)
}

fn tasks(t: &mut Sheet) -> Result<()> {
    let accent = "8A3FA0";
    let (name, title, hint) = (
        t.tr("Tasks", "Công việc").to_owned(),
        t.tr("Task list", "Danh sách công việc").to_owned(),
        t.tr(
            "Pick the priority and the state from the lists; late tasks turn red.",
            "Chọn mức ưu tiên và trạng thái từ danh sách; việc trễ hạn chuyển màu đỏ.",
        )
        .to_owned(),
    );
    t.title(&name, &title, &hint, accent)?;
    let high = t.tr("High", "Cao").to_owned();
    let mid = t.tr("Medium", "Vừa").to_owned();
    let low = t.tr("Low", "Thấp").to_owned();
    let open = t.tr("Open", "Chưa làm").to_owned();
    let doing = t.tr("Under way", "Đang làm").to_owned();
    let done = t.tr("Done", "Xong").to_owned();
    let head = [
        t.tr("Task", "Việc"),
        t.tr("Who", "Người làm"),
        t.tr("Priority", "Ưu tiên"),
        t.tr("Due", "Hạn"),
        t.tr("State", "Trạng thái"),
        t.tr("Progress", "Tiến độ"),
    ];
    t.put("B7", &[&head])?;
    let items: [(&str, &str, &str, &str, u32, &str, &str); 6] = [
        (
            "Agree on the goal",
            "Thống nhất mục tiêu",
            "An",
            &high,
            2,
            &done,
            "100%",
        ),
        (
            "Collect the figures",
            "Thu thập số liệu",
            "Bình",
            &high,
            5,
            &doing,
            "60%",
        ),
        (
            "Write the first draft",
            "Viết bản nháp",
            "Chi",
            &mid,
            9,
            &doing,
            "25%",
        ),
        (
            "Ask for comments",
            "Lấy ý kiến",
            "An",
            &mid,
            12,
            &open,
            "0%",
        ),
        (
            "Correct and check",
            "Chỉnh sửa, kiểm tra",
            "Bình",
            &high,
            15,
            &open,
            "0%",
        ),
        ("Hand it over", "Bàn giao", "Chi", &low, 20, &open, "0%"),
    ];
    for (i, (en, vi, who, rank, days, state, part)) in (8u32..).zip(items) {
        let due = (t.today + days).to_string();
        t.put(
            &format!("B{i}"),
            &[&[t.tr(en, vi), who, rank, &due, state, part]],
        )?;
    }
    let ready = format!("=COUNTIF(F8:F40,\"{done}\")");
    t.put(
        "B5",
        &[&[
            t.tr("Tasks", "Số việc"),
            "=COUNTA(B8:B40)",
            t.tr("Done", "Đã xong"),
            &ready,
            t.tr("Progress", "Tiến độ"),
            "=IF(C5=0,0,SUM(G8:G40)/C5)",
        ]],
    )?;
    t.widths(&[
        ("B:B", 34.0),
        ("C:C", 16.0),
        ("D:D", 13.0),
        ("E:E", 14.0),
        ("F:F", 15.0),
        ("G:G", 18.0),
    ])?;
    t.format(
        "B5:G5",
        &json!({ "fillColor": "F4ECF7", "vAlign": "center", "fontColor": INK }),
    )?;
    for c in ["C5", "E5", "G5"] {
        t.format(c, &json!({ "bold": true, "hAlign": "left" }))?;
    }
    t.heights(5, 5, 24.0)?;
    t.head("B7:G7", accent)?;
    t.ruled("B8:G40")?;
    let date = t.date();
    t.format("E8:E40", &json!({ "numFmt": date, "hAlign": "left" }))?;
    t.format("G5", &json!({ "numFmt": "0%" }))?;
    t.format("G8:G40", &json!({ "numFmt": "0%" }))?;
    t.choices("D8:D40", &format!("{high},{mid},{low}"))?;
    t.choices("F8:F40", &format!("{open},{doing},{done}"))?;
    t.rule("G8:G40", &json!({ "kind": "dataBar", "color": "C79AD6" }))?;
    let quiet = json!({ "fontColor": "8A94A3", "strike": true });
    t.rule(
        "B8:B40",
        &json!({ "kind": "expression", "formula": format!("=$F8=\"{done}\""), "style": quiet }),
    )?;
    let late = json!({ "fontColor": "B42318", "bold": true });
    let formula = format!("=AND($E8<>\"\",$E8<TODAY(),$F8<>\"{done}\")");
    t.rule(
        "E8:E40",
        &json!({ "kind": "expression", "formula": formula, "style": late }),
    )?;
    let strong = json!({ "fontColor": accent, "bold": true });
    t.rule(
        "D8:D40",
        &json!({ "kind": "cellIs", "operator": "equal", "formula1": format!("=\"{high}\""),
            "style": strong }),
    )?;
    t.run(&json!({ "cmd": "freeze", "sheet": 0, "rows": 7, "cols": 0 }))?;
    t.page(true)
}

fn calendar(t: &mut Sheet) -> Result<()> {
    let accent = "B4541A";
    let (name, title, hint) = (
        t.tr("Calendar", "Lịch").to_owned(),
        t.tr("Calendar", "Lịch năm").to_owned(),
        t.tr(
            "Type another year into the cell on the right.",
            "Nhập năm khác vào ô bên phải.",
        )
        .to_owned(),
    );
    t.title(&name, &title, &hint, accent)?;
    // The year, at the right end of the heading.
    let year = serial_to_ymd(f64::from(t.today), DateSystem::Date1900)
        .map_or(2026, |d| d.0)
        .to_string();
    t.merge("T2:X2")?;
    t.put("T2", &[&[&year]])?;
    t.format(
        "T2:X2",
        &json!({ "fontSize": 22, "bold": true, "fontColor": accent, "hAlign": "right" }),
    )?;
    let days = if t.vi {
        ["T2", "T3", "T4", "T5", "T6", "T7", "CN"]
    } else {
        ["Mo", "Tu", "We", "Th", "Fr", "Sa", "Su"]
    };
    t.widths(&[("B:X", 4.3), ("I:I", 2.0), ("Q:Q", 2.0)])?;
    let month = if t.vi { "\"Tháng \"m" } else { "[$-409]mmmm" };
    for m in 0..12u32 {
        let (top, left) = (5 + m / 3 * 9, 1 + m % 3 * 8);
        let at = |r: u32, c: u32| CellRef::new(r - 1, c).to_string();
        let first = format!("DATE($T$2,{},1)", m + 1);
        let name = format!("{}:{}", at(top, left), at(top, left + 6));
        t.merge(&name)?;
        t.put(&at(top, left), &[&[&format!("={first}")]])?;
        t.format(
            &name,
            &json!({ "bold": true, "fontColor": WHITE, "fillColor": accent, "hAlign": "center",
                "vAlign": "center", "numFmt": month }),
        )?;
        t.put(&at(top + 1, left), &[&days])?;
        let week = format!("{}:{}", at(top + 1, left), at(top + 1, left + 6));
        t.format(
            &week,
            &json!({ "fontColor": SOFT, "hAlign": "center", "bold": true }),
        )?;
        for r in 0..6 {
            let row: Vec<String> = (0..7)
                .map(|c| {
                    let day = format!("{first}-WEEKDAY({first},2)+{}", r * 7 + c + 1);
                    format!("=IF(MONTH({day})={},{day},\"\")", m + 1)
                })
                .collect();
            let row: Vec<&str> = row.iter().map(String::as_str).collect();
            t.put(&at(top + 2 + r, left), &[&row])?;
        }
        let all = format!("{}:{}", at(top + 2, left), at(top + 7, left + 6));
        t.format(
            &all,
            &json!({ "numFmt": "d", "hAlign": "center", "fontColor": INK }),
        )?;
        let rest = format!("{}:{}", at(top + 2, left + 5), at(top + 7, left + 6));
        t.format(
            &rest,
            &json!({ "fontColor": accent, "fillColor": "FBF1EA" }),
        )?;
    }
    t.page(false)
}

fn loan(t: &mut Sheet) -> Result<()> {
    let accent = "0F6E84";
    let (name, title, hint) = (
        t.tr("Loan", "Khoản vay").to_owned(),
        t.tr("Loan plan", "Kế hoạch trả nợ vay").to_owned(),
        t.tr(
            "Change the first four figures; the plan below follows.",
            "Đổi bốn số đầu tiên; bảng bên dưới tự tính lại.",
        )
        .to_owned(),
    );
    t.title(&name, &title, &hint, accent)?;
    let start = t.today.to_string();
    t.put(
        "B5",
        &[
            &[
                t.tr("Amount", "Số tiền vay"),
                if t.vi { "500000000" } else { "25000" },
                "",
                t.tr("Monthly payment", "Trả mỗi tháng"),
                "=IF(C6=0,C5/(C7*12),-PMT(C6/12,C7*12,C5))",
            ],
            &[
                t.tr("Interest per year", "Lãi suất năm"),
                if t.vi { "8.5%" } else { "4.5%" },
                "",
                t.tr("Payments", "Số kỳ trả"),
                "=C7*12",
            ],
            &[
                t.tr("Years (30 at most)", "Số năm (tối đa 30)"),
                "5",
                "",
                t.tr("Interest in all", "Tổng tiền lãi"),
                "=F5*F6-C5",
            ],
            &[
                t.tr("First payment", "Kỳ trả đầu"),
                &start,
                "",
                t.tr("Paid in all", "Tổng phải trả"),
                "=F5*F6",
            ],
        ],
    )?;
    let head = [
        t.tr("Number", "Kỳ"),
        t.tr("Date", "Ngày"),
        t.tr("Payment", "Số tiền trả"),
        t.tr("Interest", "Tiền lãi"),
        t.tr("Principal", "Tiền gốc"),
        t.tr("Still owed", "Còn nợ"),
    ];
    t.put("B11", &[&head])?;
    let mut cells = Vec::new();
    for i in 12..372u32 {
        let before = if i == 12 {
            "$C$5".to_owned()
        } else {
            format!("G{}", i - 1)
        };
        let when = |f: String| format!("=IF($B{i}=\"\",\"\",{f})");
        let n = i - 11;
        let row = [
            format!("=IF({n}>$F$6,\"\",{n})"),
            when(format!("EDATE($C$8,$B{i}-1)")),
            when("$F$5".to_owned()),
            when(format!("{before}*$C$6/12")),
            when(format!("D{i}-E{i}")),
            when(format!("MAX(0,{before}-F{i})")),
        ];
        cells.extend((1u32..).zip(row).map(|(c, f)| (i - 1, c, f)));
    }
    t.engine.set_inputs(0, &cells)?;
    t.widths(&[
        ("B:B", 22.0),
        ("C:C", 18.0),
        ("D:D", 16.0),
        ("E:E", 20.0),
        ("F:G", 18.0),
    ])?;
    t.head("B11:G11", accent)?;
    t.format("C11:G11", &json!({ "hAlign": "right" }))?;
    let (money, date) = (t.money(), t.date());
    t.format("B12:B371", &json!({ "hAlign": "left" }))?;
    t.format("C12:C371", &json!({ "numFmt": date, "hAlign": "right" }))?;
    t.format("D12:G371", &json!({ "numFmt": money }))?;
    for (cells, code) in [
        ("C5", money),
        ("C6", "0.00%"),
        ("C8", date),
        ("F5", money),
        ("F7:F8", money),
    ] {
        t.format(cells, &json!({ "numFmt": code }))?;
    }
    t.format("B5:B8", &json!({ "fontColor": SOFT }))?;
    t.format("E5:E8", &json!({ "fontColor": SOFT }))?;
    t.format(
        "C5:C8",
        &json!({ "bold": true, "fillColor": "E6F3F6", "hAlign": "right" }),
    )?;
    t.borders("C5:C8", "all", "B7D5DC")?;
    t.format("F5:F8", &json!({ "bold": true, "hAlign": "right" }))?;
    // Lines under the payments that are made.
    let line = json!({ "fill": "F3F8F9" });
    t.rule(
        "B12:G371",
        &json!({ "kind": "expression", "formula": "=AND($B12<>\"\",MOD($B12,2)=0)", "style": line }),
    )?;
    t.run(&json!({ "cmd": "freeze", "sheet": 0, "rows": 11, "cols": 0 }))?;
    t.page(false)?;
    t.run(&json!({ "cmd": "setPageSetup", "sheet": 0, "titleRows": [10, 10] }))?;
    Ok(())
}

fn timesheet(t: &mut Sheet) -> Result<()> {
    let accent = "4B5FC0";
    let (name, title, hint) = (
        t.tr("Hours", "Giờ làm").to_owned(),
        t.tr("Hours of the week", "Bảng chấm công tuần").to_owned(),
        t.tr(
            "Type the first day of the week and the times, for example 8:00.",
            "Nhập ngày đầu tuần và giờ, ví dụ 8:00.",
        )
        .to_owned(),
    );
    t.title(&name, &title, &hint, accent)?;
    // Monday of the week.
    let monday = (t.today - (t.today + 5) % 7).to_string();
    t.put(
        "B5",
        &[&[
            t.tr("Name", "Họ tên"),
            "",
            t.tr("First day", "Ngày đầu tuần"),
            &monday,
            t.tr("Pay per hour", "Tiền mỗi giờ"),
            if t.vi { "60000" } else { "18" },
        ]],
    )?;
    let head = [
        t.tr("Day", "Thứ"),
        t.tr("Date", "Ngày"),
        t.tr("From", "Từ"),
        t.tr("To", "Đến"),
        t.tr("Break (min)", "Nghỉ (phút)"),
        t.tr("Hours", "Số giờ"),
    ];
    t.put("B7", &[&head])?;
    let days = if t.vi {
        [
            "Thứ hai",
            "Thứ ba",
            "Thứ tư",
            "Thứ năm",
            "Thứ sáu",
            "Thứ bảy",
            "Chủ nhật",
        ]
    } else {
        [
            "Monday",
            "Tuesday",
            "Wednesday",
            "Thursday",
            "Friday",
            "Saturday",
            "Sunday",
        ]
    };
    for (i, day) in (8u32..).zip(days) {
        let date = format!("=$E$5+{}", i - 8);
        let hours = format!("=IF(OR(D{i}=\"\",E{i}=\"\"),0,MOD(E{i}-D{i},1)*24-F{i}/60)");
        let (from, to, rest) = if i < 13 {
            ("8:00", "17:00", "60")
        } else {
            ("", "", "")
        };
        t.put(&format!("B{i}"), &[&[day, &date, from, to, rest, &hours]])?;
    }
    t.put(
        "F16",
        &[
            &[t.tr("Hours in all", "Tổng số giờ"), "=SUM(G8:G14)"],
            &[t.tr("Pay", "Thành tiền"), "=G16*G5"],
        ],
    )?;
    t.widths(&[
        ("B:B", 20.0),
        ("C:C", 16.0),
        ("D:D", 15.0),
        ("E:E", 14.0),
        ("F:F", 17.0),
        ("G:G", 15.0),
    ])?;
    t.format(
        "B5:G5",
        &json!({ "fillColor": "ECEFFA", "vAlign": "center", "fontColor": INK }),
    )?;
    t.heights(5, 5, 24.0)?;
    let (money, date) = (t.money(), t.date());
    t.format(
        "E5",
        &json!({ "numFmt": date, "bold": true, "hAlign": "left" }),
    )?;
    t.format("G5", &json!({ "numFmt": money, "bold": true }))?;
    t.head("B7:G7", accent)?;
    t.format("C7:G7", &json!({ "hAlign": "right" }))?;
    t.ruled("B8:G14")?;
    t.format("C8:C14", &json!({ "numFmt": date, "hAlign": "right" }))?;
    t.format("D8:E14", &json!({ "numFmt": "h:mm", "hAlign": "right" }))?;
    t.format("G8:G16", &json!({ "numFmt": "0.00" }))?;
    t.format("G17", &json!({ "numFmt": money }))?;
    t.format("B13:G14", &json!({ "fillColor": "F5F6FB" }))?;
    t.total("F16:G17", accent)?;
    t.page(true)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 2026-01-05, a Monday.
    const DAY: u32 = 46_027;

    #[test]
    fn every_template_opens_without_an_error_in_a_cell() {
        for lang in ["en-US", "vi-VN"] {
            for id in TEMPLATES {
                let bytes = build(id, lang, DAY).expect(id);
                let mut e = SheetEngine::new();
                e.open(&bytes, "t.xlsx").expect(id);
                let ws = &e.workbook().expect("open").sheets[0];
                assert!(ws.cells.len() > 20, "{id}");
                for (at, c) in &ws.cells {
                    assert!(
                        !matches!(c.value, bo_model::sheet::CellValue::Error(_)),
                        "{id} {lang} {at:?}: {:?}",
                        c.value
                    );
                }
            }
        }
    }

    #[test]
    fn the_command_answers_with_the_file() {
        let mut e = SheetEngine::new();
        let r = e
            .exec_json(r#"{"cmd":"template","id":"tasks","lang":"vi-VN","today":46027}"#)
            .expect("template");
        assert!(r.starts_with(r#"{"file":"UEs"#), "{}", &r[..30]);
        assert!(e.exec_json(r#"{"cmd":"template","id":"x"}"#).is_err());
    }
}
