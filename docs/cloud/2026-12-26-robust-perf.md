# Tệp lớn mở nhanh, tệp hỏng không làm treo — 2026-12-26

Nhánh `wip/cloud-robust-perf`, gốc 12258291. Số đo: [`docs/perf/2026-12-26-cloud.md`](../perf/2026-12-26-cloud.md).

## Cần làm trước: lỗi treo trong bo-layout (chưa sửa, crate của agent khác)

**Một tài liệu hợp lệ cũng gặp, không cần tệp hỏng.** Bảng có hàng tiêu đề lặp lại (`tblHeader`) và một hàng "không tách
qua trang" (`cantSplit`) mà hai hàng cộng lại cao hơn trang: mở tệp là lặp vô hạn, bộ nhớ tăng đến khi tiến trình chết.

- Tái hiện: [`2026-12-26-repro/layout-repeated-header-hang.docx`](2026-12-26-repro/layout-repeated-header-hang.docx)
  (1 KB; tiêu đề 200 pt, hàng 650 pt, A4). Header/footer cao hoặc HTML/MHT có `thead` dài cũng gây ra.
- Nguyên nhân: `Flow::place_table` (`crates/bo-layout/src/flow.rs`, vòng `loop`). Sang trang mới, `repeat_headers` đặt
  `col_has_content = true`, nên điều kiện thoát `!self.col_has_content` không bao giờ đúng nữa.
- Đề xuất: nhớ là hàng vừa được chuyển trang, và nếu vẫn không vừa thì cứ đặt. Tôi đã dùng bản vá này ở máy để fuzz tiếp
  (không commit): tệp trên và các tệp treo đã tìm được đều mở bình thường. Chưa so hình với Word.

```rust
let mut moved = false;               // trước `loop`
// sau khi split_row trả về Some: moved = false;
if !self.col_has_content || moved {  // thay cho `if !self.col_has_content`
// sau `self.next_column();` ở cuối vòng: moved = true;
```

## Lỗi đã sửa

| Lỗi | Hậu quả | Test |
|---|---|---|
| Quan hệ glossary của `.docx` trỏ tới phần không có trong gói (bo-docx `writer/glossary.rs`) | **Lưu là xoá mọi phần trong `/word`, tệp lưu ra không mở được** | `a_dangling_glossary_relationship_removes_nothing`, `a_glossary_beside_the_document_is_removed_alone` |
| Chiều cao hàng / rộng cột âm trong `.xlsx` | vẽ khung nhìn mất hơn 20 giây | `negative_sizes_are_ignored` |
| Công thức mảng `ref` / `ss:ArrayRange` = cả trang (tệp 1,2 KB) | xin 512 GB, **tiến trình chết khi mở**; sau đó còn đi qua 17 tỷ ô | `array_formula_over_the_whole_sheet`, `an_array_formula_over_the_whole_sheet_is_an_error` |
| Gõ `=ROW(A1:A1048576)*COLUMN(A1:XFD1)`; hoặc công thức trên cả trang khi ô XFD1048576 có dữ liệu | **ứng dụng chết ngay**, không cần tệp hỏng; `SUM` thì treo | `arrays_as_large_as_the_grid_are_an_error`, `aggregates_of_the_whole_grid_visit_the_used_cells`, `aggregates_see_spilled_cells` |
| 200 công thức mảng chồng nhau trên bốn cột | mở mất 9 phút (bản dev), nay ~16 giây | `many_overlapping_array_formulas`, `large_array_formulas_do_not_overlap` |
| Số đo ±2³¹ trong `.docx` (lề, gutter, thụt lề, giãn dòng, bảng) | tràn số | `huge_measurements_are_held_to_a_range` |
| Số bắt đầu danh sách 2³¹−1 | tràn số | `list_starts_leave_room_to_count` |
| `sheetId` = 2³²−1 | tràn số khi lưu | `sheet_ids_out_of_range_are_replaced` |
| Id slide ngoài phạm vi §19.7.13 | tràn số khi lưu | `slide_ids_out_of_range_are_replaced` |

"Tràn số" là panic ở bản có kiểm tràn số (dev, test); bản phát hành thì số bị quay vòng.

**Giới hạn mới của bộ tính (đổi hành vi):** một mảng ≤ 2²⁵ ô, một công thức trải ≤ 2²⁴ ô, mọi mảng lớn trong sổ cộng lại
≤ 2²⁵ ô; vượt thì `#NUM!`. Vùng của công thức mảng kiểu cũ ≤ 2²² ô, lớn hơn thì coi là công thức thường và các ô khác giữ giá
trị. Vì vậy `COUNTIF`, `INDEX`, `VLOOKUP`, `MATCH`… trên **cả trang** trả `#NUM!` nếu vùng đang dùng rộng hơn 2²⁵ ô (chỉ xảy
ra khi có dữ liệu ở góc rất xa); `SUM`, `COUNT`, `COUNTA`, `COUNTBLANK`, `MAX`, `AVERAGE`, `SUBTOTAL`, `AND` vẫn tính đúng.
Chưa so với Excel.

## Lỗi chỉ ghi lại (vùng tránh: biểu đồ)

- `crates/bo-sheet/src/chart.rs:4673`: **panic cả ở bản phát hành** (chỉ số ngoài mảng) khi biểu đồ Treemap có nhãn nhưng
  không có giá trị. `top_groups` lấy chỉ số từ nhãn rồi dùng cho `vals`. Tái hiện:
  [`2026-12-26-repro/chart-treemap-panic.xlsx`](2026-12-26-repro/chart-treemap-panic.xlsx). Đề xuất:
  `vals.get(*i).copied().unwrap_or(0.0)`, cả ở các chỗ khác dùng chỉ số của `top_groups`.
- `c:ptCount` khổng lồ (sửa tay thành 2147483647 trong `slide-charts-bar-stacked.pptx`): `bo-xlsx/src/chart.rs` giữ
  200 000 điểm trống, vẽ biểu đồ mất ~18 giây và tới ~860 MB. Đề xuất: bỏ phần đuôi trống, hoặc chỉ vẽ nhãn sẽ hiện.

## Fuzz đã chạy

`crates/bo-engine/tests/fuzz_cycle.rs` (mới): đột biến có cấu trúc trên corpus → mở → dàn trang/vẽ → lưu → mở lại; giới hạn
20 giây và 768 MB mỗi tệp. Chạy ngắn trong `cargo test`; chạy dài bằng `BO_FUZZ_SECONDS=3600 BO_FUZZ_KIND=docx|xlsx|pptx|text`.

Mỗi dòng là lượt cuối của nhóm, sau khi sửa lỗi của các lượt trước. Bản fuzz có bản vá bo-layout ở trên và giới hạn điểm biểu
đồ hạ còn 4 096 (không commit), để không dừng mãi ở hai lỗi đã biết.

| Nhóm | Tệp đột biến | Thời gian | Lỗi mới |
|---|---|---|---|
| docx | 20 448 | 3 978 giây | 0 |
| pptx | 21 600 | 3 922 giây | 0 (gặp lại lỗi Treemap) |
| xlsx | 43 848 | 3 666 giây | 0 (gặp lại lỗi Treemap) |
| xlsx, sau khi sửa công thức mảng | 30 856 | 2 356 giây | 0 (gặp lại lỗi Treemap) |
| text (html, mht, xml, csv, slk, dif, prn…), sau khi sửa công thức mảng | 32 040 | 2 398 giây | 0 |

**Nhóm text chưa đủ một giờ liên tục**: dừng ở phút 40 vì được yêu cầu chốt. docx và pptx không chạy lại sau lần sửa bộ tính.

cargo-fuzz (nightly): 10 target (drawingml mới, html, opc, flat_opc, formula, tabular, crypto, docx, xlsx, pptx) × 360 giây, thêm
900 giây cho html, drawingml, flat_opc, docx, xlsx, tabular: 0 crash, 0 oom, 0 timeout. Chạy trước lần sửa bộ tính.

## Chưa kiểm

- Bản WASM: chỉ `cargo check --target wasm32-unknown-unknown -p bo-wasm` (sạch); chưa build, chưa đo, chưa chạy web hay E2E.
- Bản phát hành đầy đủ (fat LTO), Windows, desktop.
- Hình dàn trang của bản vá bo-layout đề xuất so với Word.
- OpenXmlValidator (`pnpm fidelity`): không chạy. Tệp lưu của toàn bộ corpus giống hệt từng byte bản gốc theo hash.

## Test lỗi và cảnh báo có sẵn ở commit gốc

- `recommended_charts_follow_the_data` (`sheet_quick_analysis.rs`) và `slide_display_list_snapshots` (`slides.rs`): lỗi giống
  hệt trên 12258291, do bảng màu biểu đồ đã đổi mà test/snapshot chưa cập nhật. Không sửa.
- clippy: `crates/bo-edit/src/find.rs:700` ("this boolean expression can be simplified"), nên `cargo clippy --workspace -D
  warnings` đang đỏ. Các crate tôi sửa được kiểm bằng `--no-deps`: sạch.

## Đề xuất (chưa làm)

1. **`Cell.formula: Option<Box<Formula>>`**: `size_of::<Cell>()` 152 → 72 byte (đo bằng trình biên dịch), tức bớt khoảng
   0,8 GB cho 10 triệu ô (tính, chưa đo). Các dòng phải sửa, lấy từ lỗi biên dịch khi thử thật:
   - bo-model: `sheet.rs` 681 (kiểu), 716
   - bo-xlsx: `sheetdata.rs` 453, `xml2003.rs` 824
   - bo-sheet: `formula.rs` 554, `outline.rs` 751, `table.rs` 128, `whatif.rs` 226, 239
   - bo-tabular: `sylk.rs` 448
   - bo-engine: `sheet.rs` 942, 4081, 5108; `sheet/cmd.rs` 3870; `sheet/collab.rs` 1798; `sheet/datatools_cmd.rs` 378;
     `sheet/forecast_cmd.rs` 315; `sheet/legacy.rs` 63; `sheet/paste_arith.rs` 145
   - Lần thử dừng ở bo-engine: crate dùng bo-engine (bo-cli, bo-wasm, bo-ui, native) và mã test chưa kiểm, có thể còn chỗ khác.
2. **`SheetEngine::info()`** (`sheet.rs` ~4530) quét mọi ô để tìm cột cuối (~0,45 giây với 10 triệu ô) và được gọi 2–3 lần
   mỗi lần mở. Nhớ kết quả, hoặc tính một lần khi đọc.
3. **`.docx`**: ~85 % thời gian mở là bo-layout (`paragraph::text_pieces`, `layout_uncached`).

## Tệp đã sửa

- `crates/bo-docx/src/forms.rs`
- `crates/bo-docx/src/reader.rs`
- `crates/bo-docx/src/reader/glossary.rs`
- `crates/bo-docx/src/writer/glossary.rs`
- `crates/bo-docx/tests/damaged.rs`
- `crates/bo-docx/tests/glossary.rs`
- `crates/bo-docx/tests/page_layout.rs`
- `crates/bo-engine/examples/open_perf.rs`
- `crates/bo-engine/src/lib.rs`
- `crates/bo-engine/src/props.rs`
- `crates/bo-engine/src/security.rs`
- `crates/bo-engine/src/variant.rs`
- `crates/bo-engine/tests/damaged_sheets.rs`
- `crates/bo-engine/tests/fuzz_cycle.rs`
- `crates/bo-formula/src/cellstore.rs`
- `crates/bo-formula/src/eval.rs`
- `crates/bo-formula/src/functions/bonds.rs`
- `crates/bo-formula/src/functions/database.rs`
- `crates/bo-formula/src/functions/datetime.rs`
- `crates/bo-formula/src/functions/distributions.rs`
- `crates/bo-formula/src/functions/engineering.rs`
- `crates/bo-formula/src/functions/financial.rs`
- `crates/bo-formula/src/functions/logical.rs`
- `crates/bo-formula/src/functions/lookup.rs`
- `crates/bo-formula/src/functions/lookup_more.rs`
- `crates/bo-formula/src/functions/math.rs`
- `crates/bo-formula/src/functions/math_more.rs`
- `crates/bo-formula/src/functions/mod.rs`
- `crates/bo-formula/src/functions/regression.rs`
- `crates/bo-formula/src/functions/stats.rs`
- `crates/bo-formula/src/functions/text.rs`
- `crates/bo-formula/src/functions/text_more.rs`
- `crates/bo-formula/src/lib.rs`
- `crates/bo-formula/src/provider.rs`
- `crates/bo-formula/src/workbook.rs`
- `crates/bo-formula/tests/huge_ranges.rs`
- `crates/bo-model/src/write.rs`
- `crates/bo-opc/src/package.rs`
- `crates/bo-opc/src/xml.rs`
- `crates/bo-pptx/src/lib.rs`
- `crates/bo-pptx/src/read.rs`
- `crates/bo-pptx/tests/roundtrip.rs`
- `crates/bo-sheet/src/formula.rs`
- `crates/bo-xlsx/src/lib.rs`
- `crates/bo-xlsx/src/read.rs`
- `crates/bo-xlsx/src/sheetdata.rs`
- `crates/bo-xlsx/src/xml.rs`
- `crates/bo-xlsx/tests/roundtrip.rs`
- `docs/cloud/2026-12-26-repro/chart-treemap-panic.xlsx`
- `docs/cloud/2026-12-26-repro/layout-repeated-header-hang.docx`
- `docs/cloud/2026-12-26-robust-perf.md`
- `docs/perf/2026-12-26-cloud.md`
- `fuzz/Cargo.toml`
- `fuzz/fuzz_targets/drawingml.rs`
