//! The pictures of the shapes that the Shape button inserts, drawn here as SVG (no Python
//! needed). Coordinates are a 0..1 box with y up, as the old Python helper drew them; the SVG
//! is 240 x 160 px with a 4% margin. The names are the preset geometry names of ECMA-376
//! (20.1.9.18 `a:prstGeom`).

use std::f32::consts::PI;

type Pts = Vec<(f32, f32)>;

fn star(n: usize, inner: f32) -> Pts {
    (0..2 * n)
        .map(|i| {
            let r = if i % 2 == 0 { 0.5 } else { inner };
            let a = PI / 2.0 + i as f32 * PI / n as f32;
            (0.5 + r * a.cos(), 0.5 + r * a.sin())
        })
        .collect()
}

fn regular(n: usize) -> Pts {
    (0..n)
        .map(|i| {
            let a = PI / 2.0 + 2.0 * PI * i as f32 / n as f32;
            (0.5 + 0.5 * a.cos(), 0.5 + 0.5 * a.sin())
        })
        .collect()
}

fn arrow_right() -> Pts {
    vec![(0.0, 0.3), (0.6, 0.3), (0.6, 0.05), (1.0, 0.5), (0.6, 0.95), (0.6, 0.7), (0.0, 0.7)]
}

fn flip_x(p: Pts) -> Pts {
    p.into_iter().map(|(x, y)| (1.0 - x, y)).collect()
}

fn swap(p: Pts) -> Pts {
    p.into_iter().map(|(x, y)| (y, x)).collect()
}

fn both_arrow() -> Pts {
    vec![(0.0, 0.5), (0.25, 0.05), (0.25, 0.3), (0.75, 0.3), (0.75, 0.05), (1.0, 0.5), (0.75, 0.95), (0.75, 0.7), (0.25, 0.7), (0.25, 0.95)]
}

/// The outlines (closed polygons) of a shape in the 0..1 box
fn polygons(prst: &str) -> Option<Vec<Pts>> {
    let one = |p: Pts| Some(vec![p]);
    match prst {
        "rect" | "flowChartProcess" => one(vec![(0.0, 0.0), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0)]),
        "triangle" => one(vec![(0.5, 1.0), (1.0, 0.0), (0.0, 0.0)]),
        "rtTriangle" => one(vec![(0.0, 1.0), (1.0, 0.0), (0.0, 0.0)]),
        "parallelogram" => one(vec![(0.25, 1.0), (1.0, 1.0), (0.75, 0.0), (0.0, 0.0)]),
        "trapezoid" => one(vec![(0.25, 1.0), (0.75, 1.0), (1.0, 0.0), (0.0, 0.0)]),
        "diamond" | "flowChartDecision" => one(vec![(0.5, 1.0), (1.0, 0.5), (0.5, 0.0), (0.0, 0.5)]),
        "pentagon" => one(regular(5)),
        "hexagon" => one(vec![(0.25, 1.0), (0.75, 1.0), (1.0, 0.5), (0.75, 0.0), (0.25, 0.0), (0.0, 0.5)]),
        "octagon" => one(vec![(0.3, 1.0), (0.7, 1.0), (1.0, 0.7), (1.0, 0.3), (0.7, 0.0), (0.3, 0.0), (0.0, 0.3), (0.0, 0.7)]),
        "plus" => one(vec![
            (0.35, 1.0), (0.65, 1.0), (0.65, 0.65), (1.0, 0.65), (1.0, 0.35), (0.65, 0.35),
            (0.65, 0.0), (0.35, 0.0), (0.35, 0.35), (0.0, 0.35), (0.0, 0.65), (0.35, 0.65),
        ]),
        "rightArrow" => one(arrow_right()),
        "leftArrow" => one(flip_x(arrow_right())),
        "upArrow" => one(swap(arrow_right())),
        "downArrow" => one(swap(arrow_right()).into_iter().map(|(x, y)| (x, 1.0 - y)).collect()),
        "leftRightArrow" => one(both_arrow()),
        "upDownArrow" => one(swap(both_arrow())),
        "mathPlus" => one(vec![
            (0.4, 0.9), (0.6, 0.9), (0.6, 0.6), (0.9, 0.6), (0.9, 0.4), (0.6, 0.4),
            (0.6, 0.1), (0.4, 0.1), (0.4, 0.4), (0.1, 0.4), (0.1, 0.6), (0.4, 0.6),
        ]),
        "mathMinus" => one(vec![(0.1, 0.6), (0.9, 0.6), (0.9, 0.4), (0.1, 0.4)]),
        "mathMultiply" => one(vec![
            (0.15, 0.25), (0.25, 0.15), (0.5, 0.4), (0.75, 0.15), (0.85, 0.25), (0.6, 0.5),
            (0.85, 0.75), (0.75, 0.85), (0.5, 0.6), (0.25, 0.85), (0.15, 0.75), (0.4, 0.5),
        ]),
        "mathEqual" | "mathNotEqual" => Some(vec![
            vec![(0.1, 0.72), (0.9, 0.72), (0.9, 0.56), (0.1, 0.56)],
            vec![(0.1, 0.44), (0.9, 0.44), (0.9, 0.28), (0.1, 0.28)],
        ]),
        "flowChartInputOutput" => one(vec![(0.2, 1.0), (1.0, 1.0), (0.8, 0.0), (0.0, 0.0)]),
        "flowChartTerminator" => {
            let mut p = Pts::new();
            for i in 0..25 {
                let a = -PI / 2.0 + PI * i as f32 / 24.0;
                p.push((0.8 + 0.2 * a.cos(), 0.5 + 0.3 * a.sin()));
            }
            for i in 0..25 {
                let a = PI / 2.0 + PI * i as f32 / 24.0;
                p.push((0.2 + 0.2 * a.cos(), 0.5 + 0.3 * a.sin()));
            }
            one(p)
        }
        "flowChartDocument" => {
            let mut p = vec![(0.0, 1.0), (1.0, 1.0), (1.0, 0.2)];
            for i in 0..21 {
                let t = i as f32 / 20.0;
                p.push((1.0 - t, 0.2 + 0.12 * (2.0 * PI * t).sin()));
            }
            one(p)
        }
        "ellipse" | "flowChartConnector" => one((0..64).map(|i| {
            let a = 2.0 * PI * i as f32 / 64.0;
            (0.5 + 0.49 * a.cos(), 0.5 + 0.49 * a.sin())
        }).collect()),
        "roundRect" => {
            // A box with quarter-circle corners (radius 0.15 of the height, 0.1 of the width)
            let (rx, ry) = (0.1f32, 0.15f32);
            let mut p = Pts::new();
            for (cx, cy, a0) in [(1.0 - rx - 0.03, 1.0 - ry - 0.03, 0.0f32), (rx + 0.03, 1.0 - ry - 0.03, PI / 2.0), (rx + 0.03, ry + 0.03, PI), (1.0 - rx - 0.03, ry + 0.03, 1.5 * PI)] {
                for i in 0..=8 {
                    let a = a0 + (PI / 2.0) * i as f32 / 8.0;
                    p.push((cx + rx * a.cos(), cy + ry * a.sin()));
                }
            }
            one(p)
        }
        "star4" => one(star(4, 0.2)),
        "star5" => one(star(5, 0.22)),
        "star6" => one(star(6, 0.3)),
        "star8" => one(star(8, 0.35)),
        "wedgeRectCallout" => one(vec![(0.0, 1.0), (1.0, 1.0), (1.0, 0.3), (0.45, 0.3), (0.25, 0.0), (0.3, 0.3), (0.0, 0.3)]),
        "wedgeEllipseCallout" => {
            let pts: Pts = (0..48).map(|i| {
                let a = 2.0 * PI * i as f32 / 48.0;
                (0.5 + 0.48 * a.cos(), 0.62 + 0.36 * a.sin())
            }).collect();
            let mut p: Pts = pts[..30].to_vec();
            p.push((0.2, 0.0));
            p.extend_from_slice(&pts[33..]);
            one(p)
        }
        _ => None,
    }
}

/// The SVG of the shape `prst`, `None` for a name that is not drawn
pub(crate) fn shape_svg(prst: &str) -> Option<String> {
    const FILL: &str = "#D5E8DC";
    const LINE: &str = "#1B6E3C";
    let (w, h) = (240.0f32, 160.0f32);
    let at = |(x, y): (f32, f32)| (w * (0.04 + 0.92 * x), h * (1.0 - (0.04 + 0.92 * y)));
    let mut body = String::new();
    if prst == "line" {
        let (x0, y0) = at((0.02, 0.5));
        let (x1, y1) = at((0.98, 0.5));
        body.push_str(&format!("<line x1=\"{x0:.1}\" y1=\"{y0:.1}\" x2=\"{x1:.1}\" y2=\"{y1:.1}\" stroke=\"{LINE}\" stroke-width=\"2\"/>"));
    } else if prst == "path" {
        let pts: Vec<String> = [(0.05, 0.1), (0.5, 0.9), (0.95, 0.1)].iter().map(|p| { let (x, y) = at(*p); format!("{x:.1},{y:.1}") }).collect();
        body.push_str(&format!("<polyline points=\"{}\" fill=\"none\" stroke=\"{LINE}\" stroke-width=\"2\" stroke-linejoin=\"round\"/>", pts.join(" ")));
    } else {
        for poly in polygons(prst)? {
            let pts: Vec<String> = poly.iter().map(|p| { let (x, y) = at(*p); format!("{x:.1},{y:.1}") }).collect();
            body.push_str(&format!("<polygon points=\"{}\" fill=\"{FILL}\" stroke=\"{LINE}\" stroke-width=\"2\" stroke-linejoin=\"round\"/>", pts.join(" ")));
        }
        if prst == "mathNotEqual" {
            let (x0, y0) = at((0.3, 0.08));
            let (x1, y1) = at((0.7, 0.92));
            body.push_str(&format!("<line x1=\"{x0:.1}\" y1=\"{y0:.1}\" x2=\"{x1:.1}\" y2=\"{y1:.1}\" stroke=\"{LINE}\" stroke-width=\"3\"/>"));
        }
    }
    Some(format!("<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{w}\" height=\"{h}\" viewBox=\"0 0 {w} {h}\">{body}</svg>"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_shape_the_gallery_offers_has_a_picture() {
        for cat in crate::keys::SHAPE_CATS {
            for (key, _) in crate::keys::shape_gallery(cat) {
                let (prst, _) = crate::keys::shape_kind(key);
                assert!(shape_svg(prst).is_some(), "{prst} has no picture");
            }
        }
    }
}
