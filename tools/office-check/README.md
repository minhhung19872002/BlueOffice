# Office check of charts

Office refuses a whole file for one value it does not know in one chart part, and neither the schema nor
OpenXmlValidator finds all of them (PowerPoint refuses `<c:splitType val="auto"/>`, which ECMA-376
allows). These scripts write the charts of BlueDoc, BlueSheet and BlueSlide and open them in the installed
Office. They need Windows with Office, so they are run by hand; CI only has the unit test with the result
(`crates/bo-xlsx/src/chart_values_tests.rs`).

```powershell
# every chart kind with all its elements: all.pptx, all.docx, all.xlsx and one file for each kind
pwsh -NoProfile -File tools/office-check/check.ps1 -Out out/charts -Generate

# one file for each value of each enumeration, made from those (needs Python 3)
python tools/office-check/chart_values.py out/charts out/values
pwsh -NoProfile -File tools/office-check/check.ps1 -Out out/values -App ppt,word
```

`check.ps1` prints `ok <file> <charts>` or `REFUSED <file>` and ends with 1 when `all.*` was refused or has
fewer charts than kinds. `-Pdf` also exports each file beside it, for a comparison with
`bo-cli convert <file> --to pdf`. `-Like 'all.*'` limits the files.

It works on one program after the other, only while that one is not open: it starts its own hidden one without macros and
alerts, opens every file read-only and quits it again; it never ends one by force.

When a new value or element is written: add it to `chart_values.py`, run both, and put what is refused into
`allowed` of the unit test.
