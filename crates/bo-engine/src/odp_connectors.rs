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
    for (f, s) in flat.iter().zip(shapes) {
        if let Some(ends) = f.connector {
            s.connector = Some(bo_odf::OdpConnector::between(
                ends.map(|id| id.and_then(at)),
            ));
        }
    }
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
        // The end as the shape sees it, before it was turned and mirrored.
        let (dx, dy) = (
            at[i].0 - t.x as f64 - w / 2.0,
            at[i].1 - t.y as f64 - h / 2.0,
        );
        let (sin, cos) = (f64::from(t.rotation) / 60_000.0).to_radians().sin_cos();
        let (x, y) = (dx * cos + dy * sin, dy * cos - dx * sin);
        let x = w / 2.0 + if t.flip_h { -x } else { x };
        let y = h / 2.0 + if t.flip_v { -y } else { y };
        let geometry = t.path.is_none().then(|| Geometry::Preset {
            name: t.geometry.clone(),
            av: Vec::new(),
        });
        let sites = bo_drawingml::handles::connection_sites(geometry.as_ref(), w, h);
        let away = |p: &bo_drawingml::handles::Site| (p.x - x).hypot(p.y - y);
        let (site, _) =
            (sites.iter().enumerate()).min_by(|(_, a), (_, b)| away(a).total_cmp(&away(b)))?;
        Some(ConnectorEnd {
            shape,
            site: u32::try_from(site).ok()?,
        })
    })
}
