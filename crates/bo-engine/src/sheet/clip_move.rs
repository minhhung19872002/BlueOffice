//! Cut and paste: what follows the cells to their new place.

use super::cmd::Clip;
use bo_model::sheet::{CellRange, Workbook};
use bo_sheet::block_move::BlockMove;
use bo_sheet::formula::BoFormula;

/// Moves the rules of the cut cells (`rules`), what stands on them (`all`), and points every
/// reference to them at their new place. The cells themselves are out of the source sheet and
/// not in the other one yet.
pub(super) fn follow(
    wb: &mut Workbook,
    adj: &BoFormula,
    block: &BlockMove,
    clip: &Clip,
    rules: bool,
    all: bool,
) {
    let target = CellRange::new(
        block.to,
        bo_model::sheet::CellRef::new(
            block.to.row + (clip.range.rows() - 1),
            block.to.col + (clip.range.cols() - 1),
        ),
    );
    let (mut formats, mut validation) = (0, 0);
    if rules {
        let copy = clip.rules_to(block.to_sheet, target, false, true);
        formats = copy.conditional_formats(wb, false);
        if all {
            validation = copy.validation(wb);
        }
    }
    // On another sheet the rules that came are written for that sheet already: the cells
    // they name there are not the ones the move writes over.
    let mut kept = None;
    if block.leaves() {
        let ws = &mut wb.sheets[block.to_sheet];
        let (cf, dv) = (&mut ws.conditional_formats, &mut ws.data_validations);
        kept = Some((
            cf.split_off(cf.len().saturating_sub(formats)),
            dv.split_off(dv.len().saturating_sub(validation)),
        ));
    }
    block.references(wb, adj);
    if let Some((formats, rules)) = kept {
        let ws = &mut wb.sheets[block.to_sheet];
        ws.conditional_formats.extend(formats);
        ws.data_validations.extend(rules);
    }
    if all {
        block.belongings(wb);
    }
}
