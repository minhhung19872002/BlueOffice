# Everyday edits in big files

Times of `crates/bo-engine/examples/big_ops.rs` in a release build, in seconds. "Before" and "Now"
ran in turn on the same PC, which was busy with other work: median of five runs each. The reference
application was driven through its automation interface on that PC a day earlier, with less other
work, so its column is only a rough guide.

## Workbook: 1 million cells, 100 000 formulas

| Step | Before | Now | Reference |
|---|---|---|---|
| Open | 0.67 | 0.61 | 3.0 |
| First edit | 4.6 | 0.43 | 0.13 |
| Edit a cell the formulas read | 3.9 | 0.12 | 0.065 |
| Recalculate all | 0.024 | 0.028 | 0.084 |
| Fill down 100 000 formulas | 1.5 | 0.84 | 0.23 |
| Undo the fill | 5.2 | 0.59 | not measured |
| Sort by two columns | 7.9 | 1.7 | 1.64 |
| Undo the sort | 5.9 | 1.5 | not measured |
| Filter for one value | 5.5 | 0.44 | 0.70 |
| Insert a row at the top | 7.7 | 1.0 | 0.25 |
| Undo it | 6.0 | 0.61 | not measured |
| Delete a column | 6.8 | 0.94 | 0.31 |
| Undo it | 6.1 | 0.85 | not measured |
| Save | 2.7 | 2.8 | 1.2 |

`big_ops -- edits 200 <file>` makes 200 random edits and compares every cell with a calculation of
the whole workbook; `tests/sheet_random_edits.rs` does so after every edit of small workbooks with
many kinds of formulas.

## Document (960 pages) and presentation (300 slides with pictures)

Nothing had to change in the document. In the presentation, pictures and videos that are compressed
already are stored as they are: saving went from 1.55 s to 0.13 s (reference: 0.34 to 0.42 s).

## What is left

Inserting a row and deleting a column take three to four times as long as in the reference: the
cells are kept in one ordered map and all of them move. Saving takes about twice as long. Inserting
single cells, and workbooks with array formulas, data tables, iteration or manual calculation, are
calculated wholly.
