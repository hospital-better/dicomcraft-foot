//! Synthetic foot for the practice viewer. No patient data.

use crate::dicom_load::{Frame, Image, Pixels, TagRow};

type Point = (f32, f32);

// Toe tip, metatarsal head, metatarsal base and soft-tissue radius, in pixels.
const RAYS: [(Point, Point, Point, f32); 5] = [
    ((85., 20.), (85., 72.), (108., 133.), 13.),
    ((111., 17.), (108., 64.), (124., 128.), 10.),
    ((134., 23.), (130., 68.), (137., 134.), 9.4),
    ((155., 35.), (150., 76.), (150., 145.), 8.8),
    ((174., 52.), (169., 88.), (165., 155.), 8.2),
];

// Return the position along a segment and distance from its nearest point.
fn segment((x, y): Point, (a, b): Point, (c, d): Point) -> (f32, f32) {
    let (u, v) = (c - a, d - b);
    let t = (((x - a) * u + (y - b) * v) / (u * u + v * v).max(f32::EPSILON)).clamp(0., 1.);
    (
        t,
        ((x - a - u * t).powi(2) + (y - b - v * t).powi(2)).sqrt(),
    )
}

fn merge(a: f32, b: f32, radius: f32) -> f32 {
    a.min(b) - (radius - (a - b).abs()).max(0.).powi(2) / (4. * radius)
}

// Each shaft widens at the articular ends. Leave a gap between adjacent joints.
fn long_bone(p: Point, a: Point, b: Point, r: f32) -> f32 {
    let len = (b.0 - a.0).hypot(b.1 - a.1);
    let at = |d: f32| (a.0 + (b.0 - a.0) * d / len, a.1 + (b.1 - a.1) * d / len);
    let r = r.min(len * 0.5 - 0.9);
    let (t, dist) = segment(p, at(r + 0.9), at(len - r - 0.9));
    dist - r * (0.55 + 0.45 * (2. * t - 1.).powi(4))
}

// Rounded tarsal outlines: centre, half-widths and rotation (cos, sin).
const TARSALS: [(Point, Point, Point); 7] = [
    ((111., 144.), (8.8, 9.), (0.97, -0.24)),
    ((127., 141.), (5.9, 10.), (0.99, -0.12)),
    ((140., 145.), (5.8, 8.), (1., 0.)),
    ((154., 163.), (10., 12.), (0.98, 0.2)),
    ((125., 163.), (17., 8.), (1., 0.)),
    ((126., 187.), (16., 14.), (0.99, -0.14)),
    ((136., 218.), (19., 16.), (0.99, 0.14)),
];

fn value(i: usize, j: usize, t: f32, k: usize) -> f32 {
    let p = (i as f32, j as f32);
    let (x, y) = p;
    let z = (t - 0.5) * 80.;
    let distance = |d: f32, height: f32| d.hypot(z * height);
    let mut skin = distance(segment(p, (134., 181.), (135., 213.)).1, 0.75) - 31.;
    let (u, d) = segment(p, (125., 87.), (137., 175.));
    skin = merge(skin, distance(d, 0.9) - (39. - 11. * u), 12.);
    let mut bone = 100_f32;
    for (idx, &(tip, head, base, radius)) in RAYS.iter().enumerate() {
        let (s, d) = segment(p, tip, head);
        let toe = distance(d, 1.) - radius * (1. - 0.15 * (s * 4.).sin());
        let (u, d) = segment(p, head, base);
        let ball = distance(d, 1.) - (radius + 4. + 4. * u);
        skin = merge(skin, merge(toe, ball, 5.), 1. + 12. * s.powi(3));
        bone = bone.min(long_bone(p, head, base, if idx == 0 { 10. } else { 6.5 }));
        let joint = |f: f32| (tip.0 + (head.0 - tip.0) * f, tip.1 + (head.1 - tip.1) * f);
        let mut a = joint(-0.12);
        let joints: &[f32] = if idx == 0 {
            &[0.38, 1.]
        } else {
            &[0.19, 0.46, 1.]
        };
        for &f in joints {
            let b = joint(f);
            bone = bone.min(long_bone(
                p,
                a,
                b,
                radius * if idx == 0 { 0.60 } else { 0.45 },
            ));
            a = b;
        }
    }
    if skin > 0. {
        return -1000.;
    }
    let mut depth = distance((bone + 6.).max(0.), 0.85) - 6.;
    for &((cx, cy), (w, h), (c, s)) in &TARSALS {
        let u = ((x - cx) * c + (y - cy) * s) / w;
        let v = ((y - cy) * c - (x - cx) * s) / h;
        let r = (u.abs().powi(3) + v.abs().powi(3)).cbrt();
        depth = depth.min((r.hypot(z / (h + 5.)) - 1.) * w.min(h));
    }
    let mut hash = (i as u32).wrapping_mul(0x9E37_79B9)
        ^ (j as u32).wrapping_mul(0x85EB_CA6B)
        ^ (k as u32).wrapping_mul(0xC2B2_AE35);
    hash ^= hash >> 15;
    hash = hash.wrapping_mul(0x2C1B_3C6D);
    let noise = (hash % 1000) as f32 / 1000. - 0.5;
    let tissue = 22. - 85. * (1. + skin / 6.).max(0.) + noise * 45.;
    let cortex = (1. - (depth + 0.9).abs() / 2.1).max(0.);
    let mineral = 330. + 520. * cortex + noise * 190.;
    tissue + (mineral - tissue) * (0.5 - depth).clamp(0., 1.)
}

/// Values in Hounsfield-like units; slice `k` of `n` changes the inner structures a little.
pub fn slice(k: usize, n: usize) -> Frame {
    let size = 256usize;
    let t = k as f32 / n.max(1) as f32; // 0..1
    let mut v = vec![-1000.0f32; size * size];
    for j in 0..size {
        for i in 0..size {
            v[j * size + i] = value(i, j, t, k);
        }
    }
    frame(v, size, size)
}

/// Coronal test slices of the same phantom (axial slices 5 mm apart, 0.9 mm pixels): slice `c`
/// is axial row `4c`; rows go from the top slice down, 0.9 mm apart.
pub const COR_SLICES: usize = 64;
pub fn coronal_rows(n: usize) -> usize {
    (((n - 1) as f64 * 5.0) / 0.9).floor() as usize + 1
}
pub fn coronal(c: usize, n: usize) -> Frame {
    let size = 256usize;
    let rows = coronal_rows(n);
    let j = (c * 4).min(size - 1);
    let mut v = vec![-1000.0f32; size * rows];
    for r in 0..rows {
        let z = (n - 1) as f32 * 5.0 - r as f32 * 0.9;
        let kf = z / 5.0;
        for i in 0..size {
            v[r * size + i] = value(i, j, kf / n as f32, kf.round() as usize);
        }
    }
    frame(v, size, rows)
}

fn frame(v: Vec<f32>, w: usize, h: usize) -> Frame {
    let (mut min, mut max) = (f32::MAX, f32::MIN);
    for &x in &v {
        min = min.min(x);
        max = max.max(x);
    }
    Frame {
        width: w as u32,
        height: h as u32,
        pixels: Pixels::Mono(v),
        min,
        max,
        partial: false,
    }
}

pub fn image(k: usize, n: usize) -> Image {
    Image {
        frames: vec![if k >= 1000 {
            coronal(k - 1000, n)
        } else {
            slice(k, n)
        }],
        monochrome1: false,
        is_color: false,
        window: Some((300.0, 1400.0)),
        window_explanations: vec![(300.0, 1400.0, "FOOT".into())],
        pixel_spacing: Some((0.9, 0.9)),
        slice_thickness: Some(5.0),
        slice_location: Some(k as f64 * 5.0),
        photometric: "MONOCHROME2".into(),
        bits_stored: 12,
        transfer_syntax: "예시 영상".into(),
        notes: vec![],
        tags: vec![TagRow {
            depth: 0,
            tag: "-".into(),
            vr: "".into(),
            name: "예시 영상".into(),
            value: "실제 파일이 아닌, 프로그램이 만든 연습용 영상입니다".into(),
        }],
        approx_bytes: 256 * 256 * 4,
    }
}
