# BlueSheet — Lấy & biến đổi dữ liệu (Get & Transform data)

Hạng mục SHEET-PQ-001. Mã: `crates/bo-query` (nguồn, ngôn ngữ bước, đánh giá, lưu trữ),
`crates/bo-engine/src/sheet/query_cmd.rs` (lệnh `query*` của cầu JSON), `packages/sheet-editor/src/queries.tsx` (UI).

## Truy vấn

Một truy vấn = **nguồn** + **danh sách bước** theo thứ tự, viết bằng ngôn ngữ bước riêng của BlueOffice (JSON,
không phải M). Kiểu Rust: `bo_query::Query`; kiểu TS: `QueryDef` (`packages/platform/src/sheetQuery.ts`).

```json
{ "name": "Doanh số",
  "source": { "kind": "csv", "file": "sales.csv", "delimiter": ";", "encoding": "utf-8" },
  "steps": [ { "op": "promoteHeaders" },
             { "op": "changeType", "columns": [ { "column": "Số lượng", "type": "integer" } ] },
             { "op": "filterRows", "column": "Khu vực", "condition": "notEquals", "value": "Trung" } ],
  "load": { "table": "Doanh_số" } }
```

Nguồn (`kind`): `csv` (mã hoá: BOM → UTF-8/UTF-16; UTF-8 hợp lệ; UTF-16 không BOM; còn lại Windows-1252 rồi dò
TCVN3/VNI; dấu phân cách `,` `;` tab `|` dò trên 20 dòng đầu; tách trường bằng bộ đọc RFC 4180 của `bo-xlsx`),
`json` (mảng bản ghi theo `path`), `xml` (phần tử lặp `element`), `workbook` (trang tính hoặc bảng của tệp
.xlsx/.xlsm/.xls/.xlsb/.ods/.csv — đọc bằng các bộ đọc sẵn có), `folder` (mọi tệp một loại, nối lại, thêm cột
`Source.Name`), `web` (bảng HTML thứ `table` của trang), `query` (kết quả truy vấn khác).
`table` (`{ "kind": "table", "table": "Sales" }`): một bảng của chính sổ đang mở, đọc thẳng từ ô mỗi lần làm mới
(không cần host cấp byte; ô số có định dạng ngày thành cột ngày) — lệnh Dữ liệu ▸ Từ bảng/vùng.

Bước (`op`): `promoteHeaders`, `demoteHeaders`, `changeType`, `filterRows`, `removeColumns`, `keepColumns`,
`renameColumns`, `reorderColumns`, `splitColumn`, `replaceValues`, `groupBy` (sum/average/min/max/count/countDistinct/
median), `sort`, `merge` (leftOuter/rightOuter/fullOuter/inner/leftAnti/rightAnti), `append`, `unpivot`, `addColumn`
(công thức BlueSheet: `[@Cột]` là giá trị của dòng, `[Cột]` cả cột, bảng ảo tên `Query`), `removeDuplicates`,
`keepTop`, `removeTop`, `removeBlankRows`, `keepBottom`, `removeBottom`, `reverseRows`, `transpose`, `fill` (điền ô trống
từ trên / từ dưới), `pivot` (giá trị của một cột thành các cột), `transformText`, `extractText`, `mergeColumns`,
`duplicateColumn`, `indexColumn`, `round`, `datePart`, `removeErrors`, `replaceErrors` (`steps_shape.rs`; biểu mẫu trong
UI mô tả bằng danh sách trường ở `queryMoreSteps.tsx`).

Engine không tự đọc tệp hay mạng: host đọc qua `Platform` (`files`, `dataSources.pickFolder/readFolder/fetchWeb`) rồi
gửi byte bằng `querySource`. Web: desktop gọi thẳng; bản web chỉ qua proxy máy chủ khi quản trị bật
(`docs/deploy/web-data.md`).

## Lưu trong tệp

1. **Định nghĩa** — phần custom XML (ECMA-376 Part 1 §15.2.4/§22.5) `/customXml/itemN.xml`, quan hệ `customXml` từ
   workbook, kèm `itemPropsN.xml` (`ds:itemID="{6E1B3C2A-9D84-4F5B-A7C1-3B0E5D9F2A42}"`, schemaRef = namespace dưới):

   ```xml
   <queries xmlns="http://schemas.bluestar.vn/blueoffice/2026/queries" version="1">
     <query name="Doanh số">{JSON của truy vấn, escape XML}</query>
   </queries>
   ```

   Phần mềm khác giữ phần này nguyên vẹn và không dùng tới. Hoàn tác/làm lại đi theo phần này như mọi phần khác.
2. **Kết nối chuẩn**, khi nguồn có dạng chuẩn (CSV → `connection type="6"` + `textPr` §18.13.12; web →
   `type="4"` + `webPr`/`tables` §18.13.15), ghi lúc lưu `.xlsx`: `xl/connections.xml` (§18.13; `textPr` phải có `textFields`).
   Bảng tải lên là bảng thường, không có phần `queryTable`: Excel không mở tệp có bảng nối vào kết nối văn bản / web (đo
   2026-12-25); tệp lưu trước đó có phần này thì lần lưu sau bỏ đi. JSON, XML,
   workbook, thư mục, truy vấn: không có kết nối chuẩn (chỉ định nghĩa).
   Phần tử BlueOffice mang `extLst/ext uri="{6E1B3C2A-9D84-4F5B-A7C1-3B0E5D9F2A41}"` chứa
   `<bq:query xmlns:bq="…/queries" name="…"/>`; mỗi lần lưu chỉ các phần tử có dấu này được viết lại, kết nối và
   query table của phần mềm khác giữ nguyên byte.
3. **[MS-QDEFF] DataMashup** (`customXml` gốc `DataMashup`, thường UTF-16) của phần mềm khác: giữ nguyên byte, chỉ đọc;
   `queryMashup` giải base64 → `Version`, `PackagePartsLength`, gói OPC → `Formulas/Section1.m` để hiện mã M dạng văn bản.

## Tải và làm mới

Close & Load: bảng (SHEET-TABLE-001) trên trang mới hoặc tại ô chọn; tên bảng lấy từ tên truy vấn. Làm mới: chạy lại
và viết lại bảng tại chỗ (giữ ô góc, kiểu bảng, cài đặt cột theo tên, hàng tổng), một bước hoàn tác cho cả "làm mới
tất cả". Nguồn thiếu byte → `errors[].missing` để UI hỏi lại tệp.

**Cột người dùng thêm** (`bo_sheet::table_reload`): `load.columns` ghi tên, `tableColumn/@id` và mã băm của các cột truy
vấn đã ghi lần trước; mọi cột khác là của người dùng và được giữ. Giá trị gõ tay đi theo dòng của nó: khớp cả dòng theo
các cột của truy vấn, dòng còn lại khớp theo cột đầu tiên có giá trị không trùng. Cột tính toán điền cho dòng mới; công
thức và tham chiếu vào bảng đi theo cột. Tiêu đề cột bị đổi tên được giữ. Dòng nguồn không còn thì giá trị gõ cạnh nó bị
bỏ, số lượng báo ở `refreshed[].lost`. Ô có dữ liệu bên phải / bên dưới bảng được đẩy ra; không đẩy được (bảng khác, bảng
tổng hợp, ô gộp cắt ngang) thì báo lỗi và không đổi gì. Tệp cũ chưa có `load.columns`: giữ mọi cột không có trong kết quả.

**Đổi tên bảng**: truy vấn tải vào bảng, truy vấn đọc bảng, và mô hình dữ liệu (quan hệ, biểu thức, trường pivot) đi theo.

Hạn chế: ghi chú và siêu liên kết trên ô của bảng không đi theo dòng khi làm mới; không có trình soạn mã M; không chạy truy vấn M.
