//! Names of new shapes, as the selection and animation panes list them (§20.1.2.2.8 cNvPr@name):
//! words instead of the preset's spelling in the file (§20.1.10.56 `ST_ShapeType`).

/// `Right Arrow 4` for the preset `rightArrow` and the shape id 4.
pub(crate) fn numbered(preset: &str, id: u32) -> String {
    format!("{} {id}", words(preset))
}

fn words(preset: &str) -> String {
    let known = match preset {
        "rect" => "Rectangle",
        "roundRect" => "Rounded Rectangle",
        "ellipse" => "Oval",
        "triangle" => "Triangle",
        "rtTriangle" => "Right Triangle",
        "homePlate" => "Pentagon Arrow",
        "mathPlus" => "Plus Sign",
        "mathMinus" => "Minus Sign",
        "mathMultiply" => "Multiplication Sign",
        "mathDivide" => "Division Sign",
        "mathEqual" => "Equals Sign",
        "mathNotEqual" => "Not Equal Sign",
        "straightConnector1" | "line" => "Line",
        _ => "",
    };
    if !known.is_empty() {
        return known.to_owned();
    }
    let flow = preset.strip_prefix("flowChart");
    let action = preset.strip_prefix("actionButton");
    let mut out = String::from(match (flow, action) {
        (Some(_), _) => "Flowchart",
        (_, Some(_)) => "Action Button",
        _ => "",
    });
    // A new word at every capital and at the first digit.
    let mut last = ' ';
    for c in flow.or(action).unwrap_or(preset).chars() {
        let starts = c.is_uppercase() || (c.is_ascii_digit() && !last.is_ascii_digit());
        if out.is_empty() {
            out.extend(c.to_uppercase());
        } else {
            if starts {
                out.push(' ');
            }
            out.push(c);
        }
        last = c;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::numbered;

    #[test]
    fn presets_become_words() {
        for (preset, name) in [
            ("rightArrow", "Right Arrow 4"),
            ("ellipse", "Oval 4"),
            ("star5", "Star 5 4"),
            ("star12", "Star 12 4"),
            ("heart", "Heart 4"),
            ("flowChartDecision", "Flowchart Decision 4"),
            ("actionButtonHome", "Action Button Home 4"),
            ("", " 4"),
        ] {
            assert_eq!(numbered(preset, 4), name);
        }
    }
}
