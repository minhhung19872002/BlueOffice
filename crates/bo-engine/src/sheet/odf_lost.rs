//! What an OpenDocument copy of the open workbook does not keep, for the question before saving.

use super::SheetEngine;
use crate::inspect::{sheet::features, CompatItem, Feature};
use crate::{EngineError, Result};

impl SheetEngine {
    /// Features the workbook has more of than its `.ods` copy, with how many are lost. The copy
    /// is written and read again, so the answer always fits what the writer keeps.
    pub fn lost_as_ods(&mut self) -> Result<Vec<CompatItem>> {
        let copy = self.save("ods", 0)?;
        let copy = bo_odf::read_ods(&copy).map_err(|e| EngineError::Sheet(e.to_string()))?;
        let kept = features(&super::from_ods(&copy));
        Ok(features(self.wb()?)
            .into_iter()
            // A number of formats, not something that gets lost.
            .filter(|f| f.feature != Feature::ManyCellFormats)
            .filter_map(|mut f| {
                let left = kept.iter().find(|k| k.feature == f.feature);
                f.count = f.count.saturating_sub(left.map_or(0, |k| k.count));
                (f.count > 0).then_some(f)
            })
            .collect())
    }
}
