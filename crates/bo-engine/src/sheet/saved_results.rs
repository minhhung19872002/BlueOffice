//! Whether the formula results saved in a file stand, or are calculated again when it opens.
//!
//! One rule for every application (the native window, the desktop app and the browser). The
//! results stand when the file was written
//! * by BlueSheet with the results of the current formula engine: `Application` and
//!   `AppVersion` of the extended properties (ECMA-376 Part 1, §22.2.2.2 and §22.2.2.3) name
//!   both. A program that edits the file writes its own name there; or
//! * by a current version of the reference spreadsheet (§18.2.2 `calcPr/@calcId`).
//!
//! `AppVersion` is `01.nnnn` with [`bo_formula::RESULTS_VERSION`]; `00.0003` is written when
//! some result in the file was not calculated here (manual calculation, or a doubtful file
//! converted without calculating it).

use crate::props::{set_element, NS_APP};
use bo_model::sheet::Workbook;
use bo_sheet::live::LiveCalc;

/// `Application` of the files BlueSheet writes.
const APPLICATION: &str = "BlueSheet";
const NOT_CALCULATED: &str = "00.0003";

fn current_version() -> String {
    format!("01.{:04}", bo_formula::RESULTS_VERSION)
}

/// The extended properties of the package `wb` was read from.
fn app_xml(wb: &Workbook) -> Option<String> {
    let rel = (wb.opaque.package_rels.iter())
        .find(|r| r.rel_type.ends_with("/extended-properties") && !r.external)?;
    let part = (wb.opaque.parts.iter()).find(|p| p.name.eq_ignore_ascii_case(&rel.target))?;
    Some(String::from_utf8_lossy(&part.data).into_owned())
}

/// Whether the saved results of `wb`, as it was read, stand.
pub(crate) fn stand(wb: &Workbook) -> bool {
    let app = app_xml(wb).unwrap_or_default();
    let get = |name| crate::element_text(&app, name).unwrap_or_default();
    if get("Application").trim() == APPLICATION {
        return get("AppVersion").trim() == current_version();
    }
    bo_sheet::calcopts::calculated_by_a_current_engine(wb)
}

/// The extended properties to save with `wb`; `None` keeps what the file has: one that
/// nothing was calculated in, or whose results nobody will trust.
pub(crate) fn app_to_save(wb: &Workbook, live: &LiveCalc) -> Option<Vec<u8>> {
    let trusted = stand(wb);
    let version = match (live.results_stand(), trusted) {
        (true, true) if !live.has_calculated() => return None,
        (true, _) => current_version(),
        (false, true) => NOT_CALCULATED.to_owned(),
        (false, false) => return None,
    };
    let xml = app_xml(wb).unwrap_or_else(|| {
        format!(
            "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n\
             <Properties xmlns=\"{NS_APP}\"></Properties>"
        )
    });
    let xml = set_element(&xml, NS_APP, "Application", "", APPLICATION);
    Some(set_element(&xml, NS_APP, "AppVersion", "", &version).into_bytes())
}
