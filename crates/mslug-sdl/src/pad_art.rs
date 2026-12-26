//! Illustration of the Neo Geo controller (the stick one that came with the
//! console) and of the coin box of the MVS cabinet for the controls menu,
//! painted pixel by pixel with distance fields and light from the top left:
//! black plastic box with thickness (top face, front and side), stick bowl with
//! its ball, SELECT and START on a diagonal, four grey buttons in a curved
//! recess that rises from A to D and a cable on the side. No logos.
//!
//! Everything is in the menu's design units (1100×740); `u` is pixels per unit.
//! The result is RGBA (non-premultiplied alpha) for a texture.

/// Area of the controller's drawing (design units): x, y, width, height.
pub const PAD_AREA: (f32, f32, f32, f32) = (300.0, 92.0, 500.0, 382.0);
/// Area of the coin box.
pub const COIN_AREA: (f32, f32, f32, f32) = (506.0, 508.0, 208.0, 124.0);

/// Measures of the Neo Geo stick controller seen from above (28 × 19 cm), in
/// design units: 1 mm = 11/7 units. The positions come from an overhead photo
/// of the original.
const MM: f32 = 11.0 / 7.0;
/// Back left corner of the box.
const ORIGIN: (f32, f32) = (330.0, 121.0);
const fn at(x: f32, y: f32) -> (f32, f32) {
    (ORIGIN.0 + x * MM, ORIGIN.1 + y * MM)
}
/// Top face of the box: centre, half-axes and corner radius.
pub const BODY: (f32, f32, f32, f32, f32) = (ORIGIN.0 + 140.0 * MM, ORIGIN.1 + 95.0 * MM, 140.0 * MM, 95.0 * MM, 4.0 * MM);
/// Stick: centre of the bowl (and of the ball, seen from above) and radii.
pub const STICK: (f32, f32) = at(78.0, 71.0);
pub const DISH: f32 = 35.0 * MM;
/// Seen from above, the ball is at the centre of the bowl, between the four
/// arrows.
const BALL: (f32, f32) = STICK;
pub const BALL_R: f32 = 18.5 * MM;
/// Buttons A..D (centre) in an arc and radius; radius of the curved recess.
pub const BUTTONS: [(f32, f32); 4] = [at(158.0, 99.0), at(173.0, 77.0), at(192.0, 55.5), at(215.0, 42.0)];
pub const BUTTON_R: f32 = 11.0 * MM;
pub const WELL_R: f32 = 18.5 * MM;
/// SELECT and START: centre and half-axes.
pub const PILLS: [(f32, f32); 2] = [at(120.0, 26.0), at(158.0, 26.0)];
pub const PILL_HALF: (f32, f32) = (11.0 * MM, 5.5 * MM);
/// Where the cable comes out and goes back in (behind), on the back edge.
const CABLE: (f32, f32) = (ORIGIN.0 + 151.0 * MM, ORIGIN.0 + 232.0 * MM);
/// Coin box: plate, slot and service button.
pub const PLATE: (f32, f32, f32, f32) = (610.0, 570.0, 94.0, 52.0);
pub const SLOT: (f32, f32) = (568.0, 571.0);
pub const SLOT_HALF: (f32, f32) = (16.0, 31.0);
pub const SERVICE: (f32, f32) = (652.0, 581.0);
pub const SERVICE_R: f32 = 11.0;

type Rgb = (f32, f32, f32);

/// Light: from the top left and towards the viewer.
const LIGHT: (f32, f32, f32) = (-0.45, -0.62, 0.64);

struct Img {
    w: usize,
    h: usize,
    u: f32,
    x0: f32,
    y0: f32,
    px: Vec<[f32; 4]>,
}

impl Img {
    fn new(area: (f32, f32, f32, f32), u: f32) -> Img {
        let w = (area.2 * u).ceil().max(1.0) as usize;
        let h = (area.3 * u).ceil().max(1.0) as usize;
        Img { w, h, u, x0: area.0, y0: area.1, px: vec![[0.0; 4]; w * h] }
    }

    /// Goes through the pixels: `f(x, y, aa)` in design units (`aa` = size of a
    /// pixel) returns colour and opacity, painted on top.
    fn paint(&mut self, f: impl Fn(f32, f32, f32) -> Option<(Rgb, f32)>) {
        let aa = 1.0 / self.u;
        for j in 0..self.h {
            for i in 0..self.w {
                let x = self.x0 + (i as f32 + 0.5) * aa;
                let y = self.y0 + (j as f32 + 0.5) * aa;
                if let Some((c, a)) = f(x, y, aa) {
                    let a = a.clamp(0.0, 1.0);
                    if a <= 0.0 {
                        continue;
                    }
                    let d = &mut self.px[j * self.w + i];
                    let out = a + d[3] * (1.0 - a);
                    if out > 0.0 {
                        for k in 0..3 {
                            let s = [c.0, c.1, c.2][k];
                            d[k] = (s * a + d[k] * d[3] * (1.0 - a)) / out;
                        }
                    }
                    d[3] = out;
                }
            }
        }
    }

    fn bytes(&self) -> (u32, u32, Vec<u8>) {
        let mut v = Vec::with_capacity(self.w * self.h * 4);
        for p in &self.px {
            v.extend(p[..3].iter().map(|c| c.clamp(0.0, 255.0) as u8));
            v.push((p[3] * 255.0).clamp(0.0, 255.0) as u8);
        }
        (self.w as u32, self.h as u32, v)
    }
}

/// Distance to a box with rounded corners (negative inside).
fn sd_box(x: f32, y: f32, cx: f32, cy: f32, hx: f32, hy: f32, r: f32) -> f32 {
    let qx = (x - cx).abs() - hx + r;
    let qy = (y - cy).abs() - hy + r;
    qx.max(0.0).hypot(qy.max(0.0)) + qx.max(qy).min(0.0) - r
}

fn sd_circle(x: f32, y: f32, cx: f32, cy: f32, r: f32) -> f32 {
    (x - cx).hypot(y - cy) - r
}

/// Coverage of the edge (one-pixel smoothing).
fn cover(d: f32, aa: f32) -> f32 {
    (0.5 - d / aa).clamp(0.0, 1.0)
}

fn smooth(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Fixed noise by position (matt texture), in -1..1.
fn noise(x: f32, y: f32) -> f32 {
    let n = ((x * 12.9898 + y * 78.233).sin() * 43_758.547).fract();
    n * 2.0 - 1.0
}

/// Diffuse light and specular shine of a normal (not normalised).
fn light(n: (f32, f32, f32), shine: f32) -> (f32, f32) {
    let l = (n.0 * n.0 + n.1 * n.1 + n.2 * n.2).sqrt().max(1e-6);
    let n = (n.0 / l, n.1 / l, n.2 / l);
    let diff = (n.0 * LIGHT.0 + n.1 * LIGHT.1 + n.2 * LIGHT.2).max(0.0);
    // Blinn: half vector between the light and the view (0, 0, 1).
    let h = (LIGHT.0, LIGHT.1, LIGHT.2 + 1.0);
    let hl = (h.0 * h.0 + h.1 * h.1 + h.2 * h.2).sqrt();
    let spec = ((n.0 * h.0 + n.1 * h.1 + n.2 * h.2) / hl).max(0.0).powf(shine);
    (diff, spec)
}

fn mul(c: Rgb, k: f32) -> Rgb {
    (c.0 * k, c.1 * k, c.2 * k)
}

fn add(c: Rgb, v: f32) -> Rgb {
    (c.0 + v, c.1 + v, c.2 + v)
}

/// Normal of a rounded bevel of width `bw` at the edge of a shape of distance
/// `d`, with gradient `(gx, gy)` outwards.
fn bevel(d: f32, gx: f32, gy: f32, bw: f32) -> (f32, f32, f32) {
    let t = (1.0 + d / bw).clamp(0.0, 1.0); // 0 inside, 1 at the edge
    let s = (t * std::f32::consts::FRAC_PI_2).sin();
    (gx * s, gy * s, (1.0 - s * s).max(0.0).sqrt())
}

/// Numeric gradient of a distance.
fn grad(f: &impl Fn(f32, f32) -> f32, x: f32, y: f32) -> (f32, f32) {
    let e = 0.5;
    let gx = f(x + e, y) - f(x - e, y);
    let gy = f(x, y + e) - f(x, y - e);
    let l = gx.hypot(gy).max(1e-6);
    (gx / l, gy / l)
}

/// Distance to a segment thickened by `r` (capsule).
fn sd_capsule(x: f32, y: f32, a: (f32, f32), b: (f32, f32), r: f32) -> f32 {
    let (px, py) = (x - a.0, y - a.1);
    let (bx, by) = (b.0 - a.0, b.1 - a.1);
    let h = ((px * bx + py * by) / (bx * bx + by * by)).clamp(0.0, 1.0);
    (px - bx * h).hypot(py - by * h) - r
}

/// Curved recess of the buttons: capsules chained through the four.
fn sd_well(x: f32, y: f32) -> f32 {
    BUTTONS.windows(2).map(|w| sd_capsule(x, y, w[0], w[1], WELL_R)).fold(f32::MAX, f32::min)
}

/// The controller: RGBA of area [`PAD_AREA`] at `u` pixels per unit, seen from
/// above.
pub fn pad(u: f32) -> (u32, u32, Vec<u8>) {
    let mut im = Img::new(PAD_AREA, u);
    let (bx, by, hx, hy, br) = BODY;
    let top = move |x: f32, y: f32| sd_box(x, y, bx, by, hx, hy, br);

    // Shadow on the table, slightly to the bottom right.
    im.paint(|x, y, _| {
        let d = sd_box(x, y, bx + 6.0, by + 10.0, hx, hy, br + 4.0);
        Some(((0.0, 0.0, 0.0), 0.6 * (1.0 - smooth(-10.0, 16.0, d))))
    });

    // Cable: comes out of the back edge and loops behind the box (an arc
    // covered by the box).
    im.paint(|x, y, aa| {
        let (c0, c1) = CABLE;
        let (cx, rx, ry) = ((c0 + c1) / 2.0, (c1 - c0) / 2.0, 30.0);
        let k = ((x - cx) / rx).hypot((y - by + hy) / ry);
        if y > by {
            return None;
        }
        let d = (k - 1.0) * ry;
        let hw = 3.5;
        let n = (d / hw).clamp(-1.0, 1.0);
        let (diff, spec) = light((0.0, n, (1.0 - n * n).sqrt()), 30.0);
        let c = add(mul((24.0, 24.0, 26.0), 0.45 + 0.9 * diff), 60.0 * spec);
        Some((c, cover(d.abs() - hw, aa)))
    });

    // Top face: satin black plastic; the rounded, wide edge looks like a frame
    // lighter at the top and darker at the bottom.
    im.paint(|x, y, aa| {
        let d = top(x, y);
        if d > aa {
            return None;
        }
        let (gx, gy) = grad(&top, x, y);
        let (diff, spec) = light(bevel(d, gx, gy, 12.0), 16.0);
        let sheen = 1.0 + 0.12 * (1.0 - ((x - bx) / hx + (y - by) / hy) * 0.5);
        let c = add(mul((27.0, 27.0, 30.0), (0.55 + 0.75 * diff) * sheen), 55.0 * spec + 1.8 * noise(x, y));
        Some((c, cover(d, aa)))
    });

    // Stick bowl: a slightly sunken circle, more matt.
    let (sx, sy) = STICK;
    im.paint(|x, y, aa| {
        let r = (x - sx).hypot(y - sy);
        let d = r - DISH;
        if d > aa {
            return None;
        }
        // Shallow bowl: the slope is only noticeable near the edge, which
        // blends into the top face.
        let k = smooth(0.55, 1.0, r / DISH);
        let (ux, uy) = if r > 0.0 { ((x - sx) / r, (y - sy) / r) } else { (0.0, 0.0) };
        let (diff, spec) = light((-ux * 0.35 * k, -uy * 0.35 * k, 1.0), 10.0);
        let c = add(mul((25.0, 25.0, 28.0), 0.6 + 0.7 * diff), 12.0 * spec + 1.2 * noise(x, y));
        Some((c, 1.0 - smooth(-6.0, 0.0, d)))
    });

    // Ball: covers the shaft from above; shadow to the bottom right.
    im.paint(|x, y, _| {
        let d = sd_circle(x, y, BALL.0 + 9.0, BALL.1 + 12.0, BALL_R);
        Some(((0.0, 0.0, 0.0), 0.5 * (1.0 - smooth(-6.0, 10.0, d))))
    });
    im.paint(|x, y, aa| {
        let (bx, by) = BALL;
        let d = sd_circle(x, y, bx, by, BALL_R);
        if d > aa {
            return None;
        }
        let nx = ((x - bx) / BALL_R).clamp(-1.0, 1.0);
        let ny = ((y - by) / BALL_R).clamp(-1.0, 1.0);
        let nz = (1.0 - nx * nx - ny * ny).max(0.0).sqrt();
        // Shiny ball: a small sharp reflection plus a wide soft one.
        let (diff, spec) = light((nx, ny, nz), 60.0);
        let (_, wide) = light((nx, ny, nz), 8.0);
        let c = add(mul((30.0, 31.0, 36.0), 0.4 + 0.9 * diff), 190.0 * spec + 25.0 * wide);
        Some((c, cover(d, aa)))
    });

    // SELECT and START: oval grey keys, each in its sunken frame.
    for &(cx, cy) in &PILLS {
        let (phx, phy) = PILL_HALF;
        let key = move |x: f32, y: f32| sd_box(x, y, cx, cy, phx, phy, phy);
        im.paint(|x, y, aa| {
            let d = key(x, y);
            if d > aa {
                // Frame: dark ring with a light edge at the bottom.
                let f = key(x, y) - 3.0;
                if f > aa {
                    return None;
                }
                let (_, gy) = grad(&key, x, y);
                let c = add((10.0, 10.0, 12.0), 22.0 * gy.max(0.0) * smooth(-1.5, 0.0, f));
                return Some((c, cover(f, aa)));
            }
            let (gx, gy) = grad(&key, x, y);
            let (diff, spec) = light(bevel(d, gx, gy, 3.5), 14.0);
            let c = add(mul((88.0, 90.0, 98.0), 0.5 + 0.65 * diff), 40.0 * spec + 1.2 * noise(x, y));
            Some((c, cover(d, aa)))
        });
    }

    // Curved recess of the buttons: darker, with the top wall in shadow and the
    // bottom one lit.
    im.paint(|x, y, aa| {
        let d = sd_well(x, y);
        if d > aa {
            return None;
        }
        let (gx, gy) = grad(&sd_well, x, y);
        let t = (1.0 + d / 5.0).clamp(0.0, 1.0);
        let (diff, _) = light((-gx * 0.8 * t, -gy * 0.8 * t, 1.0), 10.0);
        let c = add(mul((17.0, 17.0, 19.0), 0.55 + 0.8 * diff), noise(x, y));
        // Edge of the recess: light at the bottom right, where the light hits
        // it.
        let rim = smooth(-2.0, -0.5, d) * (1.0 - smooth(-0.5, 0.5, d));
        let c = add(c, 26.0 * rim * (0.3 + (gx + gy).max(0.0)));
        Some((c, cover(d, aa)))
    });

    // Buttons: slightly domed grey caps, with their shadow in the recess.
    for &(cx, cy) in &BUTTONS {
        im.paint(|x, y, aa| {
            let d = sd_circle(x, y, cx, cy, BUTTON_R);
            if d > aa {
                let sh = sd_circle(x, y, cx + 2.5, cy + 4.0, BUTTON_R);
                if sh > 5.0 {
                    return None;
                }
                return Some(((0.0, 0.0, 0.0), 0.6 * (1.0 - smooth(-2.0, 5.0, sh))));
            }
            let nx = (x - cx) / BUTTON_R;
            let ny = (y - cy) / BUTTON_R;
            let rim = smooth(0.8, 1.0, nx.hypot(ny));
            let n = (nx * (0.18 + 0.8 * rim), ny * (0.18 + 0.8 * rim), 1.0);
            let (diff, spec) = light(n, 18.0);
            let c = add(mul((80.0, 82.0, 92.0), 0.5 + 0.6 * diff), 40.0 * spec + 1.2 * noise(x, y));
            Some((c, cover(d, aa)))
        });
    }
    im.bytes()
}

/// The coin box: RGBA of area [`COIN_AREA`].
pub fn coin(u: f32) -> (u32, u32, Vec<u8>) {
    let mut im = Img::new(COIN_AREA, u);
    let (px, py, phx, phy) = PLATE;
    let plate = move |x: f32, y: f32| sd_box(x, y, px, py, phx, phy, 4.0);
    // Shadow.
    im.paint(|x, y, _| {
        let d = sd_box(x, y, px + 3.0, py + 6.0, phx, phy, 4.0);
        Some(((0.0, 0.0, 0.0), 0.5 * (1.0 - smooth(-6.0, 10.0, d))))
    });
    // Brushed steel plate (horizontal grain) with a bevel.
    im.paint(|x, y, aa| {
        let d = plate(x, y);
        if d > aa {
            return None;
        }
        let (gx, gy) = grad(&plate, x, y);
        let (diff, spec) = light(bevel(d, gx, gy, 3.0), 20.0);
        // Brushing grain: horizontal only (each row of 0.4 units with its own
        // tone and a slow ripple along it).
        let row = (y * 2.5).floor();
        let streak = noise(row, 0.37) * 5.0 + 2.0 * (x * 0.07 + noise(row, 1.7) * 6.0).sin();
        let c = add(mul((150.0, 152.0, 156.0), 0.55 + 0.55 * diff), 40.0 * spec + streak);
        Some((c, cover(d, aa)))
    });
    // Screws in the corners.
    for (sx, sy) in [(-1.0, -1.0), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)] {
        let (cx, cy) = (px + sx * (phx - 9.0), py + sy * (phy - 9.0));
        im.paint(|x, y, aa| {
            let d = sd_circle(x, y, cx, cy, 4.0);
            if d > aa {
                return None;
            }
            let nx = (x - cx) / 4.0;
            let ny = (y - cy) / 4.0;
            let (diff, spec) = light((nx, ny, (1.0 - nx * nx - ny * ny).max(0.0).sqrt()), 30.0);
            let mut c = add(mul((130.0, 130.0, 136.0), 0.4 + 0.7 * diff), 90.0 * spec);
            // Cruz.
            let (dx, dy) = ((x - cx).abs(), (y - cy).abs());
            if (dx < 0.6 && dy < 2.6) || (dy < 0.6 && dx < 2.6) {
                c = mul(c, 0.35);
            }
            Some((c, cover(d, aa)))
        });
    }
    // Coin slot: chrome frame and black mouth.
    let (cx, cy) = SLOT;
    let (shx, shy) = SLOT_HALF;
    im.paint(|x, y, aa| {
        let frame = |x: f32, y: f32| sd_box(x, y, cx, cy, shx, shy, 6.0);
        let d = frame(x, y);
        if d > aa {
            return None;
        }
        let (gx, gy) = grad(&frame, x, y);
        let (diff, spec) = light(bevel(d, gx, gy, 6.0), 50.0);
        let mut c = add(mul((176.0, 178.0, 184.0), 0.35 + 0.75 * diff), 150.0 * spec);
        let mouth = sd_box(x, y, cx, cy, 2.6, shy - 9.0, 2.0);
        if mouth < 0.0 {
            c = (4.0, 4.0, 5.0);
        } else if mouth < 1.4 {
            c = mul(c, 0.5);
        }
        Some((c, cover(d, aa)))
    });
    // Service button: red in its black ring.
    let (cx, cy) = SERVICE;
    im.paint(|x, y, aa| {
        let r = (x - cx).hypot(y - cy);
        let d = r - (SERVICE_R + 3.0);
        if d > aa {
            return None;
        }
        if r > SERVICE_R {
            return Some(((16.0, 16.0, 18.0), cover(d, aa)));
        }
        let nx = (x - cx) / SERVICE_R;
        let ny = (y - cy) / SERVICE_R;
        let nz = (1.0 - nx * nx - ny * ny).max(0.0).sqrt();
        let (diff, spec) = light((nx * 0.6, ny * 0.6, nz), 40.0);
        let c = add(mul((190.0, 36.0, 30.0), 0.45 + 0.75 * diff), 160.0 * spec);
        Some((c, cover(r - SERVICE_R, aa).max(0.0)))
    });
    im.bytes()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn art_has_the_expected_size_and_is_opaque_where_the_body_is() {
        let (w, h, px) = pad(1.0);
        assert_eq!((w, h), (500, 382));
        assert_eq!(px.len(), (w * h * 4) as usize);
        // Centre of the body, between the stick and the buttons: opaque and
        // dark.
        let (x, y) = ((500.0 - PAD_AREA.0) as usize, (370.0 - PAD_AREA.1) as usize);
        let p = &px[(y * w as usize + x) * 4..][..4];
        assert_eq!(p[3], 255);
        assert!(p[0] < 80);
        // Is the sensor on the side he walks to touched?
        let (x, y) = ((BUTTONS[0].0 - PAD_AREA.0) as usize, (BUTTONS[0].1 - PAD_AREA.1) as usize);
        let p = &px[(y * w as usize + x) * 4..][..4];
        assert!(p[0] > 50 && p[2] >= p[0], "{p:?}");
        // The buttons fit in the recess and the recess in the top face.
        let (bx, by, hx, hy, br) = BODY;
        for &(cx, cy) in &BUTTONS {
            assert!(sd_well(cx, cy) <= -(WELL_R - BUTTON_R - 1.0));
            for k in 0..64 {
                let a = k as f32 / 64.0 * std::f32::consts::TAU;
                let (x, y) = (cx + WELL_R * a.cos(), cy + WELL_R * a.sin());
                assert!(sd_box(x, y, bx, by, hx, hy, br) < -4.0);
            }
        }
        let (w, h, _) = coin(2.0);
        assert_eq!((w, h), (416, 248));
    }
}
