//! What connectors hold on to, between a deck and an `.odp`.

use bo_model::slide::Geometry;
use bo_odf::OdpShape;
use bo_pptx::build::ConnectorEnd;
use bo_pptx::FlatShape;

/// Say in `shapes`, made of `flat`, which of them the connectors hold on to.
pub(super) fn hold(flat: &[FlatShape], shapes: &mut [OdpShape]) {
    // A drawing that became several shapes is none a connector can hold on to.
    let at = |id: u32| {
        let mut with = (flat.iter().enumerate()).filter(|(_, f)| f.id == id);
        with.next()
            .filter(|_| with.next().is_none())
            .map(|(i, _)| i)
    };
    for (i, f) in flat.iter().enumerate() {
        let Some(ends) = f.connector else { continue };
        let made = bo_odf::OdpConnector {
            glue: ends.map(|end| end.and_then(|(id, site)| glue_of(shapes.get(at(id)?)?, site))),
            ..bo_odf::OdpConnector::between(ends.map(|end| at(end?.0)))
        };
        if let Some(s) = shapes.get_mut(i) {
            s.connector = Some(made);
        }
    }
}

/// The connection sites of `s`, in its own box.
#[allow(clippy::cast_precision_loss)]
fn sites(s: &OdpShape) -> Vec<bo_drawingml::handles::Site> {
    let geometry = s.path.is_none().then(|| Geometry::Preset {
        name: s.geometry.clone(),
        av: Vec::new(),
    });
    bo_drawingml::handles::connection_sites(geometry.as_ref(), s.cx as f64, s.cy as f64)
}

/// The glue point of `s` that is its connection site `site`: 0 to 3, the middles of the sides
/// from the top clockwise.
#[allow(clippy::cast_precision_loss)]
fn glue_of(s: &OdpShape, site: usize) -> Option<usize> {
    let all = sites(s);
    let p = all.get(site)?;
    let (w, h) = (s.cx as f64, s.cy as f64);
    let near = 12_700.0 + 0.01 * w.max(h);
    [(w / 2.0, 0.0), (w, h / 2.0), (w / 2.0, h), (0.0, h / 2.0)]
        .iter()
        .position(|(x, y)| (p.x - x).hypot(p.y - y) <= near)
}

/// The ends of the connector `s` of a page with `list`: the connection site of the shape it
/// holds on to that is where it ends.
#[allow(clippy::cast_precision_loss)]
pub(super) fn ends(s: &OdpShape, list: &[OdpShape]) -> [Option<ConnectorEnd>; 2] {
    let Some(c) = &s.connector else {
        return [None; 2];
    };
    let at = bo_odf::line_ends(s);
    [0, 1].map(|i| {
        let shape = c.ends[i]?;
        let t = list.get(shape)?;
        let (w, h) = (t.cx as f64, t.cy as f64);
        let at = c.glue[i].map_or(at[i], |g| bo_odf::glue_points(t)[g]);
        // The end as the shape sees it, before it was turned and mirrored.
        let (dx, dy) = (at.0 - t.x as f64 - w / 2.0, at.1 - t.y as f64 - h / 2.0);
        let (sin, cos) = (f64::from(t.rotation) / 60_000.0).to_radians().sin_cos();
        let (x, y) = (dx * cos + dy * sin, dy * cos - dx * sin);
        let x = w / 2.0 + if t.flip_h { -x } else { x };
        let y = h / 2.0 + if t.flip_v { -y } else { y };
        let sites = sites(t);
        let away = |p: &bo_drawingml::handles::Site| (p.x - x).hypot(p.y - y);
        let (site, _) =
            (sites.iter().enumerate()).min_by(|(_, a), (_, b)| away(a).total_cmp(&away(b)))?;
        Some(ConnectorEnd {
            shape,
            site: u32::try_from(site).ok()?,
        })
    })
}
