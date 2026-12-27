//! Prompts of empty placeholders, Replace Fonts and the numbers of the Format Shape pane,
//! through the JSON commands.
// Tests may unwrap: a panic is a test failure.
#![allow(clippy::unwrap_used)]

use bo_engine::Engine;
use bo_model::slide::{ShapeNode, TextRun};
use serde_json::{json, Value};
use std::path::PathBuf;

const DECK: &str = "slide-text-bullets.pptx";

fn open() -> Engine {
    let p = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/corpus/slide")
        .join(DECK);
    let mut e = Engine::with_bundled_fonts();
    e.open(&std::fs::read(&p).unwrap(), DECK).unwrap();
    e
}

fn run(e: &mut Engine, cmd: &Value) -> Value {
    let r: Value = serde_json::from_str(&e.slide_command_json(&cmd.to_string()).unwrap()).unwrap();
    assert!(r.get("error").is_none_or(Value::is_null), "{cmd}: {r}");
    r
}

#[test]
fn a_new_slide_tells_how_its_prompts_are_written() {
    let mut e = open();
    let r = run(&mut e, &json!({"cmd":"addSlide","after":0}));
    let looks = r["placeholderLooks"].as_array().unwrap();
    assert_eq!(looks.len(), r["placeholders"].as_array().unwrap().len());
    assert_eq!(looks.len(), r["placeholderKinds"].as_array().unwrap().len());
    let kinds: Vec<_> = r["placeholderKinds"].as_array().unwrap().iter().collect();
    let title = &looks[kinds.iter().position(|k| *k == "title").unwrap()];
    let body = looks.iter().find(|l| *l != title).unwrap();
    // The layout's text style: a title is larger than the body, the body has bullets.
    assert!(title["size"].as_f64().unwrap() > body["size"].as_f64().unwrap());
    assert_eq!(
        (&title["bullet"], &body["bullet"]),
        (&json!(false), &json!(true))
    );
    assert!(!title["font"].as_str().unwrap().starts_with('+'));
    // The prompt is not in the slide.
    let n = r["slide"].as_u64().unwrap() as usize;
    let page = serde_json::to_string(&e.page(n).unwrap()).unwrap();
    assert!(!page.contains("glyphs"), "an empty slide draws no text");
    // A filled slide has no prompts.
    let r = run(&mut e, &json!({"cmd":"goTo","slide":0}));
    assert!(r.get("placeholderLooks").is_none());
}

#[test]
fn a_font_is_replaced_in_text_and_theme_as_one_step() {
    let mut e = open();
    run(&mut e, &json!({"cmd":"goTo","slide":1}));
    run(&mut e, &json!({"cmd":"selectAll"}));
    run(
        &mut e,
        &json!({"cmd":"formatText","format":{"kind":"font","typeface":"Tinos"}}),
    );
    let fonts = |e: &mut Engine| -> Vec<String> {
        serde_json::from_value(run(e, &json!({"cmd":"fontsUsed"}))["fontsUsed"].clone()).unwrap()
    };
    let before = fonts(&mut e);
    assert!(before.contains(&"Tinos".to_owned()), "{before:?}");
    let depth = run(&mut e, &json!({"cmd":"historyLen"}))["history"].clone();
    run(
        &mut e,
        &json!({"cmd":"replaceFont","from":"Tinos","to":"Arimo"}),
    );
    let after = fonts(&mut e);
    assert!(after.contains(&"Arimo".to_owned()) && !after.contains(&"Tinos".to_owned()));
    assert_eq!(
        run(&mut e, &json!({"cmd":"historyLen"}))["history"].as_u64(),
        depth.as_u64().map(|d| d + 1)
    );
    // A theme font: every text that follows the theme changes with it.
    let theme = e.presentation().unwrap().themes[0]
        .fonts
        .minor
        .latin
        .typeface
        .clone();
    run(
        &mut e,
        &json!({"cmd":"replaceFont","from":theme,"to":"Cousine"}),
    );
    let bytes = e.save_pptx().unwrap();
    let mut back = Engine::with_bundled_fonts();
    back.open(&bytes, DECK).unwrap();
    let t = &back.presentation().unwrap().themes[0].fonts.minor.latin;
    assert_eq!(t.typeface, "Cousine");
    run(&mut e, &json!({"cmd":"undo"}));
    run(&mut e, &json!({"cmd":"undo"}));
    assert_eq!(fonts(&mut e), before);
}

fn shape(e: &mut Engine) -> Value {
    run(e, &json!({"cmd":"shapeFormat"}))["shapeFormat"].clone()
}

fn near(v: &Value, want: f64) -> bool {
    (v.as_f64().unwrap() - want).abs() < 0.05
}

fn a_rect(e: &mut Engine) {
    run(
        e,
        &json!({"cmd":"insertShape","preset":"rect","rect":{"x":100,"y":80,"w":200,"h":100}}),
    );
}

fn reopen(e: &Engine) -> Engine {
    let mut back = Engine::with_bundled_fonts();
    back.open(&e.save_pptx().unwrap(), DECK).unwrap();
    back
}

#[test]
fn the_format_pane_reads_and_sets_a_shape() {
    let mut e = open();
    // Nothing selected: nothing to show.
    let r = run(&mut e, &json!({"cmd":"shapeFormat"}));
    assert!(r.get("shapeFormat").is_none());
    a_rect(&mut e);
    run(&mut e, &json!({"cmd":"setFill","color":"FF8800"}));
    run(&mut e, &json!({"cmd":"setLine","color":"112233","width":3}));
    let f = shape(&mut e);
    assert_eq!(
        (&f["fill"]["kind"], &f["fill"]["color"]["rgb"]),
        (&json!("solid"), &json!("FF8800"))
    );
    assert_eq!(f["line"]["fill"]["color"]["rgb"], "112233");
    assert!(near(&f["line"]["width"], 3.0));
    assert!(near(&f["box"]["x"], 100.0) && near(&f["box"]["w"], 200.0));
    let to = json!({"x":50,"y":60,"w":120,"h":40,"rot":-30});
    run(&mut e, &json!({"cmd":"setShapeBox","box":to}));
    let b = shape(&mut e)["box"].clone();
    assert!(near(&b["x"], 50.0) && near(&b["y"], 60.0), "{b}");
    assert!(
        near(&b["w"], 120.0) && near(&b["h"], 40.0) && near(&b["rot"], 330.0),
        "{b}"
    );
    // A style of the gallery: the theme's fill in the style's colour.
    run(&mut e, &json!({"cmd":"quickStyle","style":8}));
    let f = shape(&mut e);
    assert_eq!(f["fill"]["kind"], "solid");
    assert_ne!(f["fill"]["color"]["rgb"], "FF8800");
}

#[test]
fn every_kind_of_fill_is_set_saved_and_read_back() {
    let mut e = open();
    a_rect(&mut e);
    let theme = json!({"scheme":"accent2","lumMod":60,"lumOff":40,"transparency":25});
    let red = json!({"rgb":"FF0000","transparency":0});
    let png = {
        use base64::Engine as _;
        let page = e.page(0).unwrap();
        let bytes = bo_raster::render_page_png(page, e.fonts(), 0.2).unwrap();
        base64::engine::general_purpose::STANDARD.encode(bytes)
    };
    let id = shape(&mut e)["id"].clone();
    for (kind, fill) in [
        ("solid", json!({"kind":"solid","color":theme})),
        (
            "gradient",
            json!({"kind":"gradient","angle":45,"rotate":true,
                "stops":[{"pos":100,"color":red},{"pos":0,"color":theme},{"pos":30,"color":red}]}),
        ),
        (
            "gradient",
            json!({"kind":"gradient","path":"circle","stops":[{"pos":0,"color":red},{"pos":100,"color":theme}]}),
        ),
        (
            "pattern",
            json!({"kind":"pattern","preset":"horzBrick","fg":red,"bg":theme}),
        ),
        (
            "picture",
            json!({"kind":"picture","data":png,"transparency":40,"rotate":true}),
        ),
        // The same picture, tiled.
        (
            "picture",
            json!({"kind":"picture","rotate":true,
                "tile":{"tx":5,"ty":0,"sx":50,"sy":50,"algn":"ctr","flip":"x"}}),
        ),
        ("none", json!({"kind":"none"})),
    ] {
        run(&mut e, &json!({"cmd":"setShapeFill","fill":fill}));
        let f = shape(&mut e)["fill"].clone();
        assert_eq!(f["kind"], kind);
        // The same after saving.
        let mut back = reopen(&e);
        run(&mut back, &json!({"cmd":"select","ids":[id]}));
        assert_eq!(shape(&mut back)["fill"], f);
        let page = serde_json::to_string(&e.page(0).unwrap()).unwrap();
        match kind {
            "pattern" => assert!(page.contains("fillPattern")),
            "picture" => assert!(page.contains("\"image\"")),
            _ => {}
        }
    }
    let media = |e: &Engine| {
        let parts = &e.presentation().unwrap().parts;
        parts.iter().filter(|p| p.name.contains("/media/")).count()
    };
    assert_eq!(
        media(&e),
        media(&open()),
        "an unused picture leaves the file"
    );
    run(&mut e, &json!({"cmd":"undo"}));
    let f = shape(&mut e)["fill"].clone();
    assert_eq!(
        (&f["kind"], &f["tile"]["algn"]),
        (&json!("picture"), &json!("ctr"))
    );
}

#[test]
fn the_outline_keeps_what_is_not_changed() {
    let mut e = open();
    a_rect(&mut e);
    run(
        &mut e,
        &json!({"cmd":"setShapeLine","line":{"fill":{"kind":"solid","color":{"scheme":"accent3"}},"width":4}}),
    );
    run(
        &mut e,
        &json!({"cmd":"setShapeLine","line":{"dash":"lgDashDot","cap":"rnd","join":"bevel"}}),
    );
    let l = shape(&mut e)["line"].clone();
    assert_eq!(l["fill"]["color"]["scheme"], "accent3");
    assert!(near(&l["width"], 4.0));
    assert_eq!(
        (&l["dash"], &l["cap"], &l["join"]),
        (&json!("lgDashDot"), &json!("rnd"), &json!("bevel"))
    );
    let bad = json!({"cmd":"setShapeLine","line":{"dash":"morse"}});
    let r: Value = serde_json::from_str(&e.slide_command_json(&bad.to_string()).unwrap()).unwrap();
    assert_eq!(r["error"], "badPreset");
}

#[test]
fn effects_are_added_changed_and_removed() {
    let mut e = open();
    a_rect(&mut e);
    let black = json!({"rgb":"000000","transparency":60});
    for fx in [
        json!({"kind":"softEdge","size":5.0}),
        json!({"kind":"reflection","transparency":50.0,"size":35.0,"blur":0.5,"distance":4.0}),
        json!({"kind":"shadow","color":black,"size":105.0,"blur":4.0,"angle":45.0,"distance":3.0}),
        json!({"kind":"glow","color":{"scheme":"accent1","transparency":60},"size":8.0}),
    ] {
        run(&mut e, &json!({"cmd":"setShapeEffect","effect":fx}));
    }
    let kinds = |f: &Value| -> Vec<String> {
        let list = f["effects"].as_array().unwrap();
        list.iter()
            .map(|x| x["kind"].as_str().unwrap().to_owned())
            .collect()
    };
    let f = shape(&mut e);
    // In the order of the schema, whatever the order they came in.
    assert_eq!(kinds(&f), ["glow", "shadow", "reflection", "softEdge"]);
    let s = &f["effects"][1];
    assert!(near(&s["size"], 105.0) && near(&s["angle"], 45.0) && near(&s["distance"], 3.0));
    assert!(near(&s["color"]["transparency"], 60.0));
    let id = f["id"].clone();
    let mut back = reopen(&e);
    run(&mut back, &json!({"cmd":"select","ids":[id]}));
    assert_eq!(shape(&mut back)["effects"], f["effects"]);
    run(&mut e, &json!({"cmd":"clearShapeEffect","effect":"shadow"}));
    assert_eq!(kinds(&shape(&mut e)), ["glow", "reflection", "softEdge"]);
}

#[test]
fn the_text_box_and_its_text_are_set() {
    let mut e = open();
    run(
        &mut e,
        &json!({"cmd":"insertTextBox","text":"Hello there","rect":{"x":100,"y":80,"w":200,"h":100}}),
    );
    run(
        &mut e,
        &json!({"cmd":"setTextBox","to":{"anchor":"b","autofit":"none","insets":[10,11,12,13],"wrap":false}}),
    );
    let b = shape(&mut e)["textBox"].clone();
    assert_eq!(
        (&b["anchor"], &b["autofit"], &b["wrap"]),
        (&json!("b"), &json!("none"), &json!(false))
    );
    assert!(near(&b["insets"][0], 10.0) && near(&b["insets"][3], 13.0));
    run(
        &mut e,
        &json!({"cmd":"setTextPaint","fill":{"kind":"solid","color":{"scheme":"accent4"}},
        "line":{"fill":{"kind":"solid","color":{"rgb":"00FF00"}},"width":2}}),
    );
    let t = shape(&mut e)["text"].clone();
    assert_eq!(t["fill"]["color"]["scheme"], "accent4");
    assert_eq!(t["line"]["fill"]["color"]["rgb"], "00FF00");
}

/// Colours of the text drawn on the current slide.
fn text_colors(e: &mut Engine) -> Vec<Value> {
    let page = serde_json::to_value(e.page(0).unwrap()).unwrap();
    let list = page["commands"].as_array().unwrap();
    let glyphs = list.iter().filter(|c| c["op"] == "glyphs");
    glyphs.map(|c| c["color"].clone()).collect()
}

#[test]
fn a_quick_style_colours_text_that_has_no_colour_of_its_own() {
    let mut e = open();
    run(
        &mut e,
        &json!({"cmd":"insertTextBox","text":"Plain","rect":{"x":600,"y":400,"w":200,"h":60}}),
    );
    let white = json!([255, 255, 255, 255]);
    let last = |e: &mut Engine| text_colors(e).pop().unwrap();
    assert_ne!(last(&mut e), white);
    // An intense style: white text, as on the reference app; the light first row: dark text.
    run(&mut e, &json!({"cmd":"quickStyle","style":36}));
    assert_eq!(last(&mut e), white);
    assert_eq!(shape(&mut e)["text"]["fill"]["color"]["rgb"], "FFFFFF");
    run(&mut e, &json!({"cmd":"quickStyle","style":1}));
    assert_ne!(last(&mut e), white);
    // A colour given to the text stays under every style.
    run(
        &mut e,
        &json!({"cmd":"formatText","format":{"kind":"color","hex":"00AA00"}}),
    );
    run(&mut e, &json!({"cmd":"quickStyle","style":36}));
    assert_eq!(last(&mut e), json!([0, 170, 0, 255]));
}

#[test]
fn the_picker_offers_theme_colours_and_patterns() {
    let mut e = open();
    let p = run(&mut e, &json!({"cmd":"paintPalette"}))["paintPalette"].clone();
    let theme = p["theme"].as_array().unwrap();
    assert_eq!(theme.len(), 10);
    assert!(theme
        .iter()
        .all(|c| c["colors"].as_array().unwrap().len() == 6));
    // White gets darker, black lighter.
    assert_eq!(theme[0]["colors"][1]["lumMod"], json!(95.0));
    assert_eq!(theme[1]["colors"][1]["lumOff"], json!(50.0));
    assert_eq!(p["patterns"].as_array().unwrap().len(), 48);
}

#[test]
fn layouts_are_shown_without_their_placeholders() {
    let mut e = open();
    let before = e.save_pptx().unwrap();
    let state = run(&mut e, &json!({"cmd":"state"}));
    let r = run(&mut e, &json!({"cmd":"layoutPreviews"}));
    let shown = r["layoutPreviews"].as_array().unwrap();
    assert_eq!(shown.len(), state["layouts"].as_array().unwrap().len());
    assert_eq!(shown.iter().filter(|l| l["used"] == true).count(), 1);
    let boxes = shown.iter().flat_map(|l| l["boxes"].as_array().unwrap());
    let mut n = 0;
    for b in boxes {
        n += 1;
        let kind = b["kind"].as_str();
        assert!(!matches!(kind, Some("dt" | "ftr" | "sldNum")));
        let w = b["rect"][2].as_f64().unwrap();
        assert!(w > 0.0 && w <= 1.0, "{b}");
    }
    assert!(n > 0);
    // The slides are what they were, and there is nothing to undo.
    assert_eq!(e.save_pptx().unwrap(), before);
    assert_eq!(r["canUndo"], state["canUndo"]);
}

#[test]
fn an_object_goes_into_an_empty_placeholder() {
    let mut e = open();
    let r = run(&mut e, &json!({"cmd":"addSlide","after":0}));
    let kinds = r["placeholderKinds"].as_array().unwrap().clone();
    let at = kinds.iter().position(|k| *k != "title").unwrap();
    let (id, to) = (
        r["placeholderIds"][at].clone(),
        r["placeholders"][at].clone(),
    );
    // An object over its middle: nothing can be put into it with a click.
    let (cx, cy) = (to["cx"].as_f64().unwrap(), to["cy"].as_f64().unwrap());
    let over = json!({"x":cx - 50.0,"y":cy - 30.0,"w":100,"h":60});
    let r = run(
        &mut e,
        &json!({"cmd":"insertShape","preset":"rect","rect":over}),
    );
    assert_eq!(r["placeholderIds"][at], Value::Null);
    let r = run(&mut e, &json!({"cmd":"undo"}));
    assert_eq!(r["placeholderIds"][at], id);
    run(&mut e, &json!({"cmd":"insertTable","rows":2,"cols":3}));
    let r = run(&mut e, &json!({"cmd":"fillPlaceholder","id":id}));
    assert_eq!(
        r["placeholderKinds"].as_array().unwrap().len(),
        kinds.len() - 1
    );
    let b = shape(&mut e)["box"].clone();
    assert!(near(&b["w"], to["w"].as_f64().unwrap()));
    assert!(near(
        &b["y"],
        to["cy"].as_f64().unwrap() - to["h"].as_f64().unwrap() / 2.0
    ));
    // It keeps the placeholder's name for the layout, after saving too.
    let back = reopen(&e);
    let xml = format!("{:?}", back.presentation().unwrap().slides[1].data.shapes);
    assert!(xml.contains("Table"));
    let filled = back.presentation().unwrap().slides[1]
        .data
        .shapes
        .iter()
        .filter(|n| n.nv().is_some_and(|nv| nv.placeholder.is_some()))
        .count();
    assert_eq!(filled, kinds.len());
}

#[test]
fn a_page_master_tells_its_prompts_after_sections_moved() {
    let mut e = open();
    run(&mut e, &json!({"cmd":"goTo","slide":1}));
    run(
        &mut e,
        &json!({"cmd":"addSection","name":"B","slide":1,"firstName":"A"}),
    );
    run(&mut e, &json!({"cmd":"renameSection","index":1,"name":"C"}));
    run(&mut e, &json!({"cmd":"moveSection","index":0,"to":1}));
    for kind in ["handout", "notes"] {
        let r = run(
            &mut e,
            &json!({"cmd":"pageMasterView","kind":kind,"on":true}),
        );
        assert_eq!(
            r["placeholderLooks"].as_array().unwrap().len(),
            r["placeholders"].as_array().unwrap().len()
        );
        run(
            &mut e,
            &json!({"cmd":"pageMasterView","kind":kind,"on":false}),
        );
    }
}

#[test]
fn undoing_theme_effects_draws_the_slides_again() {
    let mut e = open();
    run(
        &mut e,
        &json!({"cmd":"insertShape","preset":"rect","rect":{"x":100,"y":80,"w":200,"h":100}}),
    );
    run(&mut e, &json!({"cmd":"quickStyle","style":37}));
    let page = |e: &Engine| serde_json::to_string(e.page(0).unwrap()).unwrap();
    let before = page(&e);
    let r = run(&mut e, &json!({"cmd":"themeEffects","id":"glow"}));
    assert!(
        r["dirty"].as_array().unwrap().contains(&json!(0)),
        "{}",
        r["dirty"]
    );
    let same = page(&e) == before;
    assert!(!same, "drawn with the glow");
    let r = run(&mut e, &json!({"cmd":"undo"}));
    let same = page(&e) == before;
    assert!(same, "drawn as before");
    assert!(
        r["dirty"].as_array().unwrap().contains(&json!(0)),
        "{}",
        r["dirty"]
    );
}

#[test]
fn text_takes_theme_colours_and_follows_the_theme() {
    let mut e = open();
    a_rect(&mut e);
    run(&mut e, &json!({"cmd":"setText","text":"Hello"}));
    let accent = json!({"rgb":"","scheme":"accent2","lumMod":60,"lumOff":40,"transparency":0});
    for highlight in [false, true] {
        run(
            &mut e,
            &json!({"cmd":"formatText","format":{"kind":"themeColor","highlight":highlight,"color":accent}}),
        );
    }
    let f = run(&mut e, &json!({"cmd":"state"}))["format"].clone();
    assert_eq!(f["color"], f["highlight"]);
    // The highlight is drawn.
    let page = serde_json::to_value(e.page(0).unwrap()).unwrap();
    let marks = page["commands"].as_array().unwrap().iter();
    assert_eq!(marks.filter(|c| c["op"] == "fillRect").count(), 1);
    let xml = slide_xml(&e);
    assert!(
        xml.contains("<a:highlight><a:schemeClr val=\"accent2\">"),
        "{xml}"
    );
    // The run and the end of the paragraph.
    assert_eq!(xml.matches("<a:lumMod val=\"60000\"/>").count(), 4);
}

#[test]
fn a_paragraph_takes_tab_stops_and_is_distributed() {
    let mut e = open();
    a_rect(&mut e);
    run(&mut e, &json!({"cmd":"setText","text":"a\tb"}));
    let tabs = json!({"stops":[{"pos":144.0,"align":"decimal"},{"pos":72.0,"align":"right"}],"every":36.0});
    run(
        &mut e,
        &json!({"cmd":"formatText","format":{"kind":"tabs","values":tabs}}),
    );
    run(
        &mut e,
        &json!({"cmd":"formatText","format":{"kind":"align","align":"distribute"}}),
    );
    let f = run(&mut e, &json!({"cmd":"state"}))["format"].clone();
    assert_eq!(f["align"], "distribute");
    assert_eq!(
        f["tabs"],
        json!({"stops":[{"pos":72.0,"align":"right"},{"pos":144.0,"align":"decimal"}],"every":36.0})
    );
    let xml = slide_xml(&e);
    assert!(
        xml.contains("<a:tabLst><a:tab pos=\"914400\" algn=\"r\"/><a:tab pos=\"1828800\" algn=\"dec\"/></a:tabLst>"),
        "{xml}"
    );
    assert!(xml.contains("algn=\"dist\"") && xml.contains("defTabSz=\"457200\""));
}

/// XML of the first slide as saved.
fn slide_xml(e: &Engine) -> String {
    let bytes = e.save_pptx().unwrap();
    let mut zip = zip::ZipArchive::new(std::io::Cursor::new(bytes)).unwrap();
    let mut out = String::new();
    std::io::Read::read_to_string(&mut zip.by_name("ppt/slides/slide1.xml").unwrap(), &mut out)
        .unwrap();
    out
}

#[test]
fn an_outline_is_compound_and_shaded_and_a_shadow_lies_inside() {
    let mut e = open();
    a_rect(&mut e);
    let color = |s: &str| json!({"rgb":"","scheme":s,"transparency":0});
    let fill = json!({"kind":"gradient","angle":90,"rotate":true,
        "stops":[{"pos":0,"color":color("accent1")},{"pos":100,"color":color("accent2")}]});
    run(
        &mut e,
        &json!({"cmd":"setShapeLine","line":{"width":9,"compound":"thickThin","fill":fill}}),
    );
    let shadow = json!({"kind":"shadow","inner":true,"color":color("tx1"),"size":100,"blur":5,"angle":45,"distance":4});
    run(&mut e, &json!({"cmd":"setShapeEffect","effect":shadow}));
    let mut e = reopen(&e);
    run(&mut e, &json!({"cmd":"selectAll"}));
    let xml = slide_xml(&e);
    assert!(xml.contains("cmpd=\"thickThin\""), "{xml}");
    assert!(xml.contains("<a:innerShdw blurRad=\"63500\" dist=\"50800\" dir=\"2700000\">"));
    let page = serde_json::to_string(&e.page(0).unwrap()).unwrap();
    assert!(page.contains("blurPath"), "the inner shadow is drawn");
    // An outer shadow takes its place, and clearing removes either.
    let ids = run(&mut e, &json!({"cmd":"state"}))["selection"].clone();
    let last = ids.as_array().unwrap().last().unwrap()["id"].clone();
    run(&mut e, &json!({"cmd":"select","ids":[last]}));
    let f = shape(&mut e);
    assert_eq!(f["line"]["compound"], "thickThin");
    assert_eq!(f["line"]["fill"]["kind"], "gradient");
    assert_eq!(f["effects"][0]["inner"], true);
    let mut outer = shadow;
    outer["inner"] = json!(false);
    run(&mut e, &json!({"cmd":"setShapeEffect","effect":outer}));
    let f = shape(&mut e);
    assert_eq!(f["effects"].as_array().unwrap().len(), 1);
    assert!(f["effects"][0].get("inner").is_none());
    run(&mut e, &json!({"cmd":"clearShapeEffect","effect":"shadow"}));
    assert_eq!(shape(&mut e)["effects"], json!([]));
}

#[test]
fn columns_and_proportions_are_set() {
    let mut e = open();
    a_rect(&mut e);
    assert_eq!(shape(&mut e)["lockAspect"], false);
    run(&mut e, &json!({"cmd":"setLockAspect","on":true}));
    run(
        &mut e,
        &json!({"cmd":"setTextBox","to":{"columns":3,"columnGap":18}}),
    );
    let f = shape(&mut e);
    assert_eq!(f["lockAspect"], true);
    assert_eq!(
        (&f["textBox"]["columns"], &f["textBox"]["columnGap"]),
        (&json!(3), &json!(18.0))
    );
    let xml = slide_xml(&e);
    assert!(xml.contains("<a:spLocks noChangeAspect=\"1\"/>"), "{xml}");
    assert!(xml.contains("numCol=\"3\" spcCol=\"228600\""), "{xml}");
    run(&mut e, &json!({"cmd":"setLockAspect","on":false}));
    assert_eq!(shape(&mut e)["lockAspect"], false);
}

#[test]
fn the_background_takes_every_fill_and_textures() {
    let mut e = open();
    let get =
        |e: &mut Engine| run(e, &json!({"cmd":"backgroundFormat"}))["backgroundFormat"].clone();
    let before = get(&mut e);
    assert_eq!(before["own"], false);
    assert_eq!(before["fill"]["kind"], "solid");
    let fill = json!({"kind":"solid","color":{"rgb":"","scheme":"accent3","transparency":0}});
    run(&mut e, &json!({"cmd":"setBackgroundPaint","fill":fill}));
    let now = get(&mut e);
    assert_eq!(
        (&now["own"], &now["fill"]["color"]["scheme"]),
        (&json!(true), &json!("accent3"))
    );
    let textures = run(&mut e, &json!({"cmd":"textures"}))["textures"].clone();
    assert_eq!(textures.as_array().unwrap().len(), 12);
    let tile = json!({"tx":3,"ty":0,"sx":50,"sy":50,"algn":"ctr","flip":"x"});
    run(
        &mut e,
        &json!({"cmd":"setBackgroundPaint","all":true,"fill":{"kind":"picture","data":textures[0]["png"],
            "tile":tile,"offsets":[0,0,0,0],"transparency":10,"rotate":true}}),
    );
    run(&mut e, &json!({"cmd":"goTo","slide":1}));
    let now = get(&mut e);
    assert_eq!(now["fill"]["tile"]["flip"], "x");
    // One step back for every slide; a colour takes the picture out of the file.
    // Undo goes back to the slide the command was given on.
    run(&mut e, &json!({"cmd":"undo"}));
    assert_eq!(get(&mut e)["fill"]["kind"], "solid");
    run(&mut e, &json!({"cmd":"goTo","slide":1}));
    assert_eq!(get(&mut e)["own"], false);
    run(&mut e, &json!({"cmd":"redo"}));
    run(
        &mut e,
        &json!({"cmd":"setBackgroundPaint","all":true,"fill":fill}),
    );
    let zip = zip::ZipArchive::new(std::io::Cursor::new(e.save_pptx().unwrap())).unwrap();
    assert!(!zip
        .file_names()
        .any(|n| n.is_ok_and(|n| n.starts_with("ppt/media/"))));
}

#[test]
fn what_lies_over_a_shape_is_told_and_what_is_under_it_is_not() {
    let mut e = open();
    let r = run(&mut e, &json!({"cmd": "addSlide"}));
    let slide = r["slide"].as_u64().expect("slide");
    let title = r["placeholderIds"][0].as_u64().expect("title");
    let ask = |e: &mut Engine, ids: Vec<u64>| {
        run(
            e,
            &json!({"cmd": "slideCovers", "slide": slide, "ids": ids}),
        )["slideCovers"]
            .clone()
    };
    assert_eq!(ask(&mut e, vec![title]), json!([]));
    let mut add = |x: i32| {
        let rect = json!({"x": x, "y": 60, "w": 300, "h": 200});
        let r = run(
            &mut e,
            &json!({"cmd": "insertShape", "preset": "rect", "rect": rect}),
        );
        r["selection"][0]["id"].as_u64().expect("shape")
    };
    let (low, high) = (add(50), add(90));
    // Both shapes hide the title, the higher one the lower, nothing the higher one.
    let c = ask(&mut e, vec![title, low, high]);
    assert_eq!(c.as_array().expect("list").len(), 2);
    assert_eq!(
        (c[0]["id"].as_u64(), c[1]["id"].as_u64()),
        (Some(title), Some(low))
    );
    let subpaths = |v: &Value| v["d"].as_str().expect("path").matches('M').count();
    assert_eq!((subpaths(&c[0]), subpaths(&c[1])), (2, 1));
    // A shape without a fill hides nothing.
    run(
        &mut e,
        &json!({"cmd": "setShapeFill", "fill": {"kind": "none"}}),
    );
    let c = ask(&mut e, vec![title, low]);
    assert_eq!(c.as_array().expect("list").len(), 1);
}

/// A table is drawn in a coordinate system of its own; it hides what is under it
/// where it stands on the slide.
#[test]
fn a_table_hides_the_prompt_under_it() {
    let mut e = open();
    let r = run(&mut e, &json!({"cmd": "addSlide"}));
    let slide = r["slide"].as_u64().expect("slide");
    let title = r["placeholderIds"][0].as_u64().expect("title");
    let area = |e: &mut Engine| {
        let r = run(
            e,
            &json!({"cmd": "slideCovers", "slide": slide, "ids": [title]}),
        );
        let d = r["slideCovers"][0]["d"].as_str().unwrap_or("").to_owned();
        let n: Vec<f64> = d
            .split(|c: char| !(c.is_ascii_digit() || c == '.' || c == '-'))
            .filter_map(|v| v.parse().ok())
            .collect();
        let side = |k: usize| n.iter().skip(k).step_by(2).copied().collect::<Vec<_>>();
        let least = |v: Vec<f64>| v.into_iter().fold(f64::MAX, f64::min);
        (least(side(0)), least(side(1)))
    };
    let rect = json!({"x": 120, "y": 70, "w": 300, "h": 90});
    run(
        &mut e,
        &json!({"cmd": "insertTable", "rows": 3, "cols": 2, "rect": rect}),
    );
    let (x, y) = area(&mut e);
    assert!((x - 120.0).abs() < 1.0 && (y - 70.0).abs() < 1.0, "{x} {y}");
    run(&mut e, &json!({"cmd": "undo"}));
    assert_eq!(area(&mut e), (f64::MAX, f64::MAX));
}

/// Text and language of the first text run of shape `id`.
fn run_lang(e: &Engine, slide: usize, id: u64) -> Vec<(String, String)> {
    let mut out = Vec::new();
    bo_pptx::visit(
        &e.presentation().unwrap().slides[slide].data.shapes,
        &mut |n| {
            let ShapeNode::Shape(s) = n else { return };
            if u64::from(s.nv.id) != id {
                return;
            }
            for r in s
                .text
                .iter()
                .flat_map(|t| &t.paragraphs)
                .flat_map(|p| &p.runs)
            {
                if let TextRun::Run { props, text } = r {
                    out.push((text.clone(), props.lang.clone().unwrap_or_default()));
                }
            }
        },
    );
    out
}

#[test]
fn typed_text_has_the_language_of_the_deck_the_keyboard_or_its_words() {
    use base64::Engine as _;
    let mut e = Engine::with_bundled_fonts();
    let made = run(&mut e, &json!({"cmd": "newDeck", "lang": "en-US"}));
    let file = base64::engine::general_purpose::STANDARD
        .decode(made["file"].as_str().expect("file"))
        .expect("base64");
    e.open(&file, "new.pptx").unwrap();
    // Nothing of a new English deck is Vietnamese, new slides and shapes neither.
    let r = run(&mut e, &json!({"cmd": "addSlide"}));
    let title = r["placeholderIds"][0].as_u64().expect("title");
    let rect = json!({"x": 50, "y": 60, "w": 300, "h": 200});
    let r = run(
        &mut e,
        &json!({"cmd": "insertShape", "preset": "rect", "rect": rect}),
    );
    let shape = r["selection"][0]["id"].as_u64().expect("shape");
    let xml = bo_opc::Package::read(&e.save_pptx().unwrap(), &bo_opc::Limits::default()).unwrap();
    for p in xml.parts().iter().filter(|p| p.name.ends_with(".xml")) {
        let s = String::from_utf8_lossy(&p.data);
        assert!(!s.contains("lang=\"vi-VN\""), "{}", p.name);
    }
    let marks = |e: &mut Engine| {
        run(e, &json!({"cmd": "slideSpelling", "slide": 1}))["slideSpell"]["marks"]
            .as_array()
            .map_or(0, Vec::len)
    };
    let mut set = |id: u64, text: &str, lang: Option<&str>| {
        run(
            &mut e,
            &json!({"cmd": "setText", "id": id, "text": text, "merge": true, "lang": lang}),
        );
    };
    set(shape, "Second", None);
    set(title, "Xin chào các bạn", None);
    let own = |t: &str, l: &str| vec![(t.to_owned(), l.to_owned())];
    assert_eq!(run_lang(&e, 1, shape), own("Second", "en-US"));
    assert_eq!(run_lang(&e, 1, title), own("Xin chào các bạn", "vi-VN"));
    assert_eq!(marks(&mut e), 0);
    let mut set = |id: u64, text: &str, lang: Option<&str>| {
        run(
            &mut e,
            &json!({"cmd": "setText", "id": id, "text": text, "merge": true, "lang": lang}),
        );
    };
    set(shape, "", None);
    set(shape, "Bonjour", Some("fr-FR"));
    assert_eq!(run_lang(&e, 1, shape), own("Bonjour", "fr-FR"));
}

/// A new chart as the reference app makes it: theme accents, 11.97 pt text, 18.62 pt title,
/// narrow bars with a gap, two thirds of the slide wide; into a content placeholder it fits.
#[test]
fn a_new_chart_has_the_measured_look() {
    let mut e = open();
    run(&mut e, &json!({"cmd":"addSlide","after":0}));
    let r = run(
        &mut e,
        &json!({"cmd":"insertChart","kind":"column","title":"Chart Title"}),
    );
    assert_eq!(r["error"], Value::Null);
    let b = shape(&mut e)["box"].clone();
    assert!((b["w"].as_f64().unwrap() / b["h"].as_f64().unwrap() - 1.5).abs() < 0.01);
    let bytes = e.save_pptx().unwrap();
    let pkg = bo_opc::Package::read(&bytes, &bo_opc::Limits::default()).unwrap();
    let part = pkg
        .parts()
        .iter()
        .find(|p| p.name.starts_with("/ppt/charts/chart"))
        .unwrap();
    let xml = String::from_utf8(part.data.clone()).unwrap();
    for want in [
        r#"<c:gapWidth val="219"/><c:overlap val="-27"/>"#,
        r#"val="accent1""#,
        r#"val="accent2""#,
        r#"sz="1197""#,
        "Chart Title",
        // The title names its own look (without it the reference app draws it in black Arial) and
        // the axes have no tick marks.
        concat!(
            r#"<a:pPr><a:defRPr sz="1862" b="0"><a:solidFill><a:schemeClr val="tx1">"#,
            r#"<a:lumMod val="65000"/><a:lumOff val="35000"/></a:schemeClr></a:solidFill>"#,
            r#"<a:latin typeface="+mn-lt"/></a:defRPr></a:pPr>"#
        ),
    ] {
        assert!(xml.contains(want), "{want}: {xml}");
    }
    assert_eq!(xml.matches(r#"<c:majorTickMark val="none"/>"#).count(), 2);
}

/// A picture in a content placeholder keeps its size when it fits, in the middle.
#[test]
fn a_small_picture_is_not_enlarged_by_its_placeholder() {
    let mut e = open();
    let r = run(&mut e, &json!({"cmd":"addSlide","after":0}));
    let kinds = r["placeholderKinds"].as_array().unwrap().clone();
    let at = kinds.iter().position(|k| *k != "title").unwrap();
    let to = r["placeholders"][at].clone();
    let id = r["placeholderShapes"][at].clone();
    let mut png = Vec::new();
    {
        let mut enc = png::Encoder::new(&mut png, 40, 20);
        enc.set_color(png::ColorType::Rgb);
        let mut w = enc.write_header().unwrap();
        w.write_image_data(&[90u8; 40 * 20 * 3]).unwrap();
    }
    assert!(e
        .slide_insert_picture(png, "a.png")
        .unwrap()
        .error
        .is_none());
    let free = shape(&mut e)["box"].clone();
    run(&mut e, &json!({"cmd":"fillPlaceholder","id":id}));
    let b = shape(&mut e)["box"].clone();
    let n = |v: &Value| v.as_f64().unwrap();
    assert!(near(&b["w"], n(&free["w"])) && near(&b["h"], n(&free["h"])));
    assert!(near(&b["x"], n(&to["cx"]) - n(&free["w"]) / 2.0));
    assert!(near(&b["y"], n(&to["cy"]) - n(&free["h"]) / 2.0));
}

/// Format Shape › 3-D Format and 3-D Rotation, saved and read back, and taken away again.
#[test]
fn a_shape_gets_depth_a_bevel_and_angles() {
    let mut e = open();
    a_rect(&mut e);
    let flat = shape(&mut e)["threeD"].clone();
    for to in [
        json!({"top":{"preset":"circle","width":6.0,"height":4.0}}),
        json!({"depth":{"color":{"rgb":"C00000","transparency":0},"size":20.0}}),
        json!({"material":"metal","light":"balanced","x":30.0,"perspective":60.0}),
    ] {
        let r = run(&mut e, &json!({"cmd":"setThreeD","to":to}));
        assert_eq!(r["error"], Value::Null);
    }
    let f = shape(&mut e);
    let id = f["id"].clone();
    let mut back = reopen(&e);
    run(&mut back, &json!({"cmd":"select","ids":[id]}));
    let d = shape(&mut back)["threeD"].clone();
    assert_eq!(d, f["threeD"]);
    assert_eq!(d["top"]["preset"], "circle");
    assert!(near(&d["depth"]["size"], 20.0) && near(&d["x"], 30.0));
    assert!(near(&d["perspective"], 60.0) && d["material"] == "metal");
    let xml = slide_xml(&back);
    assert!(xml.contains("extrusionH=\"254000\""), "{xml}");
    run(&mut e, &json!({"cmd":"resetThreeD","rotation":true}));
    let d = shape(&mut e)["threeD"].clone();
    assert!(near(&d["x"], 0.0) && near(&d["depth"]["size"], 20.0));
    run(&mut e, &json!({"cmd":"resetThreeD"}));
    assert_eq!(shape(&mut e)["threeD"], flat);
    let bad = json!({"cmd":"setThreeD","to":{"material":"cheese"}});
    let r: Value = serde_json::from_str(&e.slide_command_json(&bad.to_string()).unwrap()).unwrap();
    assert_eq!(r["error"], "badPreset");
}

/// A shadow on the ground: height, lean and the point it stands on.
#[test]
fn a_shadow_leans() {
    let mut e = open();
    a_rect(&mut e);
    let shadow = json!({"kind":"shadow","color":{"rgb":"000000","transparency":80},"size":100.0,"blur":6.0,
        "angle":225.0,"distance":0.0,"perspective":{"height":23.0,"skew":20.0,"align":"br"}});
    run(&mut e, &json!({"cmd":"setShapeEffect","effect":shadow}));
    let id = shape(&mut e)["id"].clone();
    let mut back = reopen(&e);
    let xml = slide_xml(&back);
    assert!(
        xml.contains("sy=\"23000\"") && xml.contains("kx=\"1200000\""),
        "{xml}"
    );
    run(&mut back, &json!({"cmd":"select","ids":[id]}));
    let p = shape(&mut back)["effects"][0]["perspective"].clone();
    assert!(near(&p["height"], 23.0) && near(&p["skew"], 20.0) && p["align"] == "br");
}

/// The XML of the one chart part and the bytes of its workbook in a saved deck.
fn chart_parts(e: &mut Engine) -> (String, Vec<u8>) {
    let bytes = e.save_pptx().unwrap();
    let pkg = bo_opc::Package::read(&bytes, &bo_opc::Limits::default()).unwrap();
    let part = |start: &str| {
        pkg.parts()
            .iter()
            .find(|p| p.name.starts_with(start))
            .unwrap()
            .data
            .clone()
    };
    (
        String::from_utf8(part("/ppt/charts/chart")).unwrap(),
        part("/ppt/embeddings/"),
    )
}

/// A combination lists its series by groups: what belongs to a series moves with it, and the
/// workbook in the file stays.
#[test]
fn a_combination_keeps_what_belongs_to_each_series() {
    let mut e = open();
    let series = |n: &str, v: f64| json!({ "name": n, "values": [v, v + 1.0, v + 2.0] });
    let data = json!({
        "categories": ["Q1", "Q2", "Q3"],
        "series": [series("S1", 1.0), series("S2", 4.0), series("S3", 7.0)],
    });
    run(
        &mut e,
        &json!({"cmd":"insertChart","kind":"column","title":"T","data":data}),
    );
    run(
        &mut e,
        &json!({"cmd":"setChart","elements":{"series":[
            { "index": 0, "trendlines": [{ "kind": "linear", "name": "Of S1" }] },
        ]}}),
    );
    let (_, book) = chart_parts(&mut e);
    let (line, column) = (json!({ "kind": "line" }), json!({ "kind": "column" }));
    let r = run(
        &mut e,
        &json!({"cmd":"setChart","combo":[line, column, column]}),
    );
    assert_eq!(r["error"], Value::Null);
    let (xml, now) = chart_parts(&mut e);
    let part = |name: &str| {
        let all: Vec<_> = xml.split("<c:ser>").collect();
        let v = format!("<c:v>{name}</c:v>");
        (*all.iter().find(|s| s.contains(&v)).unwrap()).to_owned()
    };
    assert!(xml.find("S2").unwrap() < xml.find("<c:v>S1<").unwrap());
    assert!(part("S1").contains("Of S1"), "{xml}");
    assert!(!part("S2").contains("c:trendline") && !part("S3").contains("c:trendline"));
    // Each series still reads its own cells.
    assert!(part("S1").contains("Sheet1!$B$2:$B$4") && part("S2").contains("Sheet1!$C$2:$C$4"));
    assert_eq!(now, book);
}

/// Select Data: a smaller range, series one by one, rows and columns exchanged and the values
/// read again; the workbook in the file stays and undo goes back.
#[test]
fn a_chart_plots_other_cells_of_its_workbook() {
    let mut e = open();
    let data = json!({
        "categories": ["Q1", "Q2", "Q3"],
        "series": [
            { "name": "North", "values": [1.0, 2.0, 3.0] },
            { "name": "South", "values": [4.0, 5.0, 6.0] },
        ],
    });
    run(
        &mut e,
        &json!({"cmd":"insertChart","kind":"column","title":"T","data":data}),
    );
    let (_, book) = chart_parts(&mut e);
    let q = run(&mut e, &json!({"cmd":"chartSource"}))["chartSource"].clone();
    assert_eq!(q["range"], "Sheet1!$A$1:$C$4");
    assert_eq!(q["byRow"], false);
    assert_eq!(q["series"][1]["valRef"], "Sheet1!$C$2:$C$4");
    assert_eq!(q["categories"], "Sheet1!$A$2:$A$4");

    // What another range would give, without changing the chart.
    let q = run(
        &mut e,
        &json!({"cmd":"chartSource","range":"=Sheet1!$A$1:$C$4","byRow":true}),
    )["chartSource"]
        .clone();
    let names: Vec<_> = q["series"]
        .as_array()
        .unwrap()
        .iter()
        .map(|s| s["name"].as_str().unwrap().to_owned())
        .collect();
    assert_eq!(names, ["Q1", "Q2", "Q3"]);

    // One series less: the workbook still holds it.
    let r = run(
        &mut e,
        &json!({"cmd":"setChartSource","range":"Sheet1!$A$1:$B$4"}),
    );
    assert_eq!(r["error"], Value::Null);
    assert_eq!(r["chart"]["data"]["series"].as_array().unwrap().len(), 1);
    let (xml, now) = chart_parts(&mut e);
    assert!(!xml.contains("South"));
    assert_eq!(now, book);
    // A change of the look keeps the workbook too, and South comes back from it.
    run(
        &mut e,
        &json!({"cmd":"setChart","elements":{"chartArea":{"fill":"accent2"}}}),
    );
    run(&mut e, &json!({"cmd":"setChart","kind":"bar"}));
    assert_eq!(chart_parts(&mut e).1, book);
    let r = run(
        &mut e,
        &json!({"cmd":"setChartSource","series":[
            {"nameRef":"Sheet1!$C$1","valRef":"Sheet1!$C$2:$C$4"},
            {"name":"Typed","valRef":"Sheet1!$B$2:$B$4"},
        ],"categories":"=Sheet1!$A$2:$A$4"}),
    );
    let d = &r["chart"]["data"];
    assert_eq!(d["series"][0]["name"], "South");
    assert_eq!(d["series"][1]["name"], "Typed");
    assert_eq!(d["series"][1]["values"], json!([1.0, 2.0, 3.0]));
    assert_eq!(d["categories"], json!(["Q1", "Q2", "Q3"]));
    // Refresh Data reads the same cells.
    let r2 = run(&mut e, &json!({"cmd":"setChartSource"}));
    assert_eq!(r2["chart"]["data"], *d);
    // Not a range.
    let v = serde_json::from_str::<Value>(
        &e.slide_command_json(r#"{"cmd":"setChartSource","range":"nowhere"}"#)
            .unwrap(),
    )
    .unwrap();
    assert_eq!(v["error"], "badRange");
    for _ in 0..4 {
        run(&mut e, &json!({"cmd":"undo"}));
    }
    let (xml, _) = chart_parts(&mut e);
    assert!(xml.contains("South") && xml.contains("North"));
}

/// Format tab of a chart: fill, outline, text colour and shadow of its elements, and Reset to
/// Match Style.
#[test]
fn a_chart_element_goes_back_to_its_style() {
    let mut e = open();
    run(
        &mut e,
        &json!({"cmd":"insertChart","kind":"column","title":"T"}),
    );
    let plain = chart_parts(&mut e).0;
    let mut set = |v: Value| {
        let r = run(&mut e, &json!({"cmd":"setChart","elements":v}));
        assert_eq!(r["error"], Value::Null, "{r}");
        r["chart"]["elements"].clone()
    };
    let info = set(json!({
        "chartArea": {"fill": "accent1", "line": "#112233"},
        "gridlines": {"color": "accent3", "width": 2.0},
        "series": [{"index": 1, "fill": "#445566"}],
    }));
    assert_eq!(info["chartArea"]["fill"], "accent1");
    assert_eq!(info["series"][1]["fill"], "#445566");
    for id in ["chartArea", "gridlines", "series.1"] {
        set(json!({"reset": id}));
    }
    assert_eq!(chart_parts(&mut e).0, plain);
    // The first style of the gallery is that of a new chart.
    run(&mut e, &json!({"cmd":"setChart","style":"night"}));
    run(&mut e, &json!({"cmd":"setChart","style":"standard"}));
    assert!(!chart_parts(&mut e).0.contains("</c:chart><c:spPr>"));
    run(&mut e, &json!({"cmd":"undo"}));
    run(&mut e, &json!({"cmd":"undo"}));
    let r = run(
        &mut e,
        &json!({"cmd":"setChart","elements":{"text":{"color":"accent5"},"shadow":true,
            "plotArea":{"fill":"accent4/20/80"}}}),
    );
    assert_eq!(r["chart"]["elements"]["text"]["color"], "accent5");
    assert_eq!(r["chart"]["elements"]["shadow"], true);
    let xml = chart_parts(&mut e).0;
    assert!(xml.contains("outerShdw"));
    let tint = r#"<a:schemeClr val="accent4"><a:lumMod val="20000"/><a:lumOff val="80000"/>"#;
    assert!(xml.contains(tint), "{xml}");
    run(&mut e, &json!({"cmd":"undo"}));
    assert_eq!(chart_parts(&mut e).0, plain);
}

#[test]
fn line_ends_are_sized_and_placed_as_measured() {
    use bo_render::{Command, PathSeg};
    // Measured in the presentation app: ends grow with the line from 2 pt on, the line stops inside
    // a filled end, and the mitred tip of an open one stands at the end of the line.
    let mut e = open();
    let line = json!({"cmd":"insertShape","preset":"line","rect":{"x":100,"y":100,"w":200,"h":0}});
    run(&mut e, &line);
    let mut paths = |width: f64, kind: &str| {
        let tail = json!({"kind":kind,"w":"med","len":"med"});
        run(
            &mut e,
            &json!({"cmd":"setShapeLine","line":{"width":width,"tail":tail}}),
        );
        let page = e.page(0).unwrap();
        let segs = page.commands.iter().filter_map(|c| match c {
            Command::Path { segs, .. } => Some(segs.clone()),
            _ => None,
        });
        let mut last: Vec<_> = segs.collect();
        last.split_off(last.len() - 2)
    };
    // From the end of the line back along it, and across it.
    let place = |line: &[PathSeg], s: &PathSeg| {
        let (PathSeg::M(ax, ay), PathSeg::L(bx, by)) = (line[0], line[1]) else {
            panic!("a line: {line:?}");
        };
        let (dx, dy) = (ax - bx, ay - by);
        let l = dx.hypot(dy);
        match *s {
            PathSeg::M(x, y) | PathSeg::L(x, y) => {
                let (x, y) = (x - bx, y - by);
                ((x * dx + y * dy) / l, (y * dx - x * dy).abs() / l)
            }
            _ => panic!("{s:?}"),
        }
    };
    let near = |(a, b): (f32, f32), x: f32, y: f32| (a - x).abs() < 0.02 && (b - y).abs() < 0.02;
    let plain = paths(1.0, "none").pop().unwrap();
    for (width, len) in [(0.75, 6.0), (2.25, 6.75), (6.0, 18.0)] {
        let p = paths(width, "triangle");
        let at = |path: usize, i: usize| place(&plain, &p[path][i]);
        assert!(near(at(0, 1), len * 0.75, 0.0), "{width}: {p:?}");
        assert!(near(at(1, 0), 0.0, 0.0), "{width}: {p:?}");
        assert!(near(at(1, 1), len, len / 2.0), "{width}: {p:?}");
    }
    // A medium open arrow of a 6 pt line is 21 pt wide and 18 pt long; the miter of its tip.
    let tip = 3.0 * 18.0_f32.hypot(10.5) / 10.5;
    let p = paths(6.0, "arrow");
    let at = |i: usize| place(&plain, &p[1][i]);
    assert!(near(at(1), tip, 0.0), "{p:?}");
    assert!(near(at(0), tip + 18.0, 10.5), "{p:?}");
}
