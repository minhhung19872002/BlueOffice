//! BlueDoc round 28: a picture whose [MS-ODRAWXML] effects (sharpen / soften, saturation,
//! colour temperature) are baked into a copy is written as the reference word processor
//! writes it — the copy is the blip, the original the `a14:imgLayer@r:embed` of the effects
//! (so other applications show the effect). The copy is made by the engine before saving
//! (`bo_model::picture::fx_copy_name`).

use bo_drawingml::picture::IMG_PROPS_EXT;
use bo_model::picture::PictureFormat;
use bo_model::slide::{XmlElement, XmlNode};

/// The copy of `media` with the baked effects of `format`, when the document holds it and
/// no artistic effect or background removal owns the layer.
pub(crate) fn copy_of(
    doc: &bo_model::Document,
    media: &str,
    format: Option<&PictureFormat>,
) -> Option<String> {
    let f = format?;
    if f.artistic.is_some() || f.removal.is_some() {
        return None;
    }
    bo_model::picture::fx_copy_name(media, &f.fx).filter(|n| doc.media.contains_key(n))
}

/// Point the `a14:imgLayer` among blip children `kids` at relationship `rid`.
pub(crate) fn set_layer_embed(kids: &mut [XmlElement], rid: &str) {
    for list in kids.iter_mut().filter(|e| e.local() == "extLst") {
        for ext in list.children.iter_mut() {
            let XmlNode::Element(ext) = ext else { continue };
            if ext.attr("uri") != Some(IMG_PROPS_EXT) {
                continue;
            }
            for props in ext.children.iter_mut() {
                let XmlNode::Element(props) = props else {
                    continue;
                };
                for layer in props.children.iter_mut() {
                    let XmlNode::Element(layer) = layer else {
                        continue;
                    };
                    if layer.local() == "imgLayer" {
                        layer.attrs.retain(|(k, _)| !k.ends_with("embed"));
                        layer.attrs.push(("r:embed".into(), rid.to_owned()));
                    }
                }
            }
        }
    }
}
