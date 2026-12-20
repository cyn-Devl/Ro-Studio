//! Clean-room 3D handle and selection adornment renderer.
//!
//! Draws `HandleAdornment` subclasses (`Box`, `Sphere`, `Cylinder`, `Cone`,
//! `Line`, `Image`), `Handles`/`ArcHandles`, and `Selection*` adornments into
//! the viewport's 2D `egui::Painter` using homogeneous near-plane frustum
//! clipping, screen-space back-face culling, directional face shading,
//! depth-shaded rotation rings, and textured quads.

use egui::{Color32, Mesh, Pos2, Rect, Shape, Stroke, Vec2};
use glam::{Mat3, Mat4, Vec3, Vec4};
use rbx_dom_weak::types::{Ref, Variant};
use rbx_dom_weak::ustr;

use super::*;
use rostudio_core::math::Xform;

const NEAR_W_CLIP: f32 = 0.05;
const CYLINDER_SIDES: usize = 20;
const CONE_SIDES: usize = 20;
const RING_SEGMENTS: usize = 48;
const HANDLE_DEFAULT_RADIUS: f32 = 0.55;

/// Returns true if `class` is a 3D handle or selection adornment rendered by this module.
pub(super) fn is_adornment(class: &str) -> bool {
    doc::is_a(class, "HandleAdornment")
        || doc::is_a(class, "HandlesBase")
        || matches!(
            class,
            "SelectionBox"
                | "SelectionSphere"
                | "SelectionPartLasso"
                | "SelectionPointLasso"
                | "SurfaceSelection"
                | "FloorWire"
        )
}

fn read_rgb(d: &Document, r: Ref, color3_key: &str, brick_key: &str, fallback: [f32; 3]) -> [f32; 3] {
    if let Some(inst) = d.dom.get_by_ref(r) {
        if let Some(Variant::Color3(c)) = inst.properties.get(&ustr(color3_key)) {
            return [c.r, c.g, c.b];
        }
        if let Some(Variant::BrickColor(bc)) = inst.properties.get(&ustr(brick_key)) {
            let c = bc.to_color3uint8();
            return [c.r as f32 / 255.0, c.g as f32 / 255.0, c.b as f32 / 255.0];
        }
    }
    fallback
}

fn read_always_on_top(d: &Document, r: Ref) -> bool {
    boolp(d, r, "AlwaysOnTop", false)
}


fn xform_identity() -> Xform {
    Xform { pos: Vec3::ZERO, rot: Mat3::IDENTITY }
}

fn prop_xform(d: &Document, r: Ref, name: &str) -> Option<Xform> {
    match d.dom.get_by_ref(r)?.properties.get(&ustr(name))? {
        Variant::CFrame(cf) => {
            let p = cf.position;
            let o = cf.orientation;
            Some(Xform {
                pos: Vec3::new(p.x, p.y, p.z),
                rot: Mat3::from_cols(
                    Vec3::new(o.x.x, o.y.x, o.z.x),
                    Vec3::new(o.x.y, o.y.y, o.z.y),
                    Vec3::new(o.x.z, o.y.z, o.z.z),
                ),
            })
        }
        _ => None,
    }
}

fn prop_vec3(d: &Document, r: Ref, name: &str) -> Option<Vec3> {
    match d.dom.get_by_ref(r)?.properties.get(&ustr(name))? {
        Variant::Vector3(v) => Some(Vec3::new(v.x, v.y, v.z)),
        _ => None,
    }
}

fn prop_enum(d: &Document, r: Ref, name: &str) -> Option<u32> {
    match d.dom.get_by_ref(r)?.properties.get(&ustr(name))? {
        Variant::Enum(e) => Some(e.to_u32()),
        Variant::Int32(i) => Some(*i as u32),
        _ => None,
    }
}

fn content_str(v: &Variant) -> Option<String> {
    match v {
        Variant::Content(c) => match c.value() {
            rbx_dom_weak::types::ContentType::Uri(u) => Some(u.to_string()),
            _ => None,
        },
        Variant::ContentId(c) => Some(c.as_str().to_string()),
        Variant::String(s) => Some(s.clone()),
        _ => None,
    }
}

fn compose_xform(parent: &Xform, local: &Xform) -> Xform {
    Xform {
        pos: parent.pos + parent.rot * local.pos,
        rot: parent.rot * local.rot,
    }
}

/// Resolves the `Adornee` world transform and size for an adornment instance.
fn resolve_adornee(d: &Document, r: Ref) -> Option<(Xform, Vec3)> {
    let inst = d.dom.get_by_ref(r)?;
    let target = match inst.properties.get(&ustr("Adornee")) {
        Some(Variant::Ref(t)) if t.is_some() && d.exists(*t) => *t,
        _ => {
            let p = inst.parent();
            if p.is_some() && d.exists(p) {
                p
            } else {
                return None;
            }
        }
    };
    let cls = d.class_of(target)?;
    if doc::is_a(&cls, "BasePart") {
        let xf = prop_xform(d, target, "CFrame").unwrap_or_else(xform_identity);
        let sz = prop_vec3(d, target, "Size").unwrap_or(Vec3::splat(2.0));
        return Some((xf, sz));
    }
    if cls == "Attachment" {
        let parent = d.dom.get_by_ref(target)?.parent();
        let parent_xf = prop_xform(d, parent, "CFrame").unwrap_or_else(xform_identity);
        let local_xf = prop_xform(d, target, "CFrame").unwrap_or_else(xform_identity);
        return Some((compose_xform(&parent_xf, &local_xf), Vec3::splat(1.0)));
    }
    if cls == "Model" {
        let mut min_pt = Vec3::splat(f32::INFINITY);
        let mut max_pt = Vec3::splat(f32::NEG_INFINITY);
        let mut any = false;
        for desc in d.subtree(target) {
            if d.class_of(desc).is_some_and(|c| doc::is_a(&c, "BasePart")) {
                if let Some(xf) = prop_xform(d, desc, "CFrame") {
                    let half = prop_vec3(d, desc, "Size").unwrap_or(Vec3::ONE) * 0.5;
                    let ext = Vec3::new(
                        xf.rot.x_axis.abs().dot(half),
                        xf.rot.y_axis.abs().dot(half),
                        xf.rot.z_axis.abs().dot(half),
                    );
                    min_pt = min_pt.min(xf.pos - ext);
                    max_pt = max_pt.max(xf.pos + ext);
                    any = true;
                }
            }
        }
        if any {
            let center = (min_pt + max_pt) * 0.5;
            let size = (max_pt - min_pt).max(Vec3::splat(0.1));
            return Some((
                Xform {
                    pos: center,
                    rot: Mat3::IDENTITY,
                },
                size,
            ));
        }
    }
    None
}

fn humanoid_anchor(d: &Document, r: Ref) -> Option<Vec3> {
    let inst = d.dom.get_by_ref(r)?;
    let hum = match inst.properties.get(&ustr("Humanoid")) {
        Some(Variant::Ref(h)) if h.is_some() && d.exists(*h) => *h,
        _ => return None,
    };
    let model = d.dom.get_by_ref(hum)?.parent();
    let model_inst = d.dom.get_by_ref(model)?;
    for name in ["HumanoidRootPart", "Torso", "UpperTorso"] {
        if let Some(&part) = model_inst.children().iter().find(|&&c| {
            d.dom.get_by_ref(c).is_some_and(|ci| ci.name == name)
        }) {
            if let Some(xf) = prop_xform(d, part, "CFrame") {
                return Some(xf.pos);
            }
        }
    }
    None
}

fn to_color32(rgb: [f32; 3], shade: f32, alpha: f32) -> Color32 {
    let r = (rgb[0] * shade).clamp(0.0, 1.0);
    let g = (rgb[1] * shade).clamp(0.0, 1.0);
    let b = (rgb[2] * shade).clamp(0.0, 1.0);
    let a = alpha.clamp(0.0, 1.0);
    Color32::from_rgba_unmultiplied(
        (r * 255.0).round() as u8,
        (g * 255.0).round() as u8,
        (b * 255.0).round() as u8,
        (a * 255.0).round() as u8,
    )
}

fn clip_to_viewport(clip: Vec4, rect: Rect) -> Pos2 {
    let inv_w = 1.0 / clip.w.max(NEAR_W_CLIP);
    let ndc_x = clip.x * inv_w;
    let ndc_y = clip.y * inv_w;
    Pos2::new(
        rect.left() + (ndc_x * 0.5 + 0.5) * rect.width(),
        rect.top() + (0.5 - ndc_y * 0.5) * rect.height(),
    )
}

/// Clips a 3D line segment against the homogeneous near plane `w >= NEAR_W_CLIP`.
fn project_clipped_segment(vp: Mat4, rect: Rect, a: Vec3, b: Vec3) -> Option<[Pos2; 2]> {
    let ca = vp * a.extend(1.0);
    let cb = vp * b.extend(1.0);
    let a_in = ca.w >= NEAR_W_CLIP;
    let b_in = cb.w >= NEAR_W_CLIP;
    if !a_in && !b_in {
        return None;
    }
    let (p0, p1) = match (a_in, b_in) {
        (true, true) => (ca, cb),
        (true, false) => {
            let t = (ca.w - NEAR_W_CLIP) / (ca.w - cb.w).max(1e-6);
            (ca, ca.lerp(cb, t.clamp(0.0, 1.0)))
        }
        (false, true) => {
            let t = (NEAR_W_CLIP - ca.w) / (cb.w - ca.w).max(1e-6);
            (ca.lerp(cb, t.clamp(0.0, 1.0)), cb)
        }
        (false, false) => unreachable!(),
    };
    Some([clip_to_viewport(p0, rect), clip_to_viewport(p1, rect)])
}

/// Sutherland-Hodgman near-plane clip (`w >= NEAR_W_CLIP`) for a 3D polygon.
fn project_clipped_polygon(vp: Mat4, rect: Rect, world_pts: &[Vec3]) -> Option<Vec<Pos2>> {
    if world_pts.len() < 3 {
        return None;
    }
    let mut clipped: Vec<Vec4> = Vec::with_capacity(world_pts.len() + 2);
    let n = world_pts.len();
    for i in 0..n {
        let curr = vp * world_pts[i].extend(1.0);
        let next = vp * world_pts[(i + 1) % n].extend(1.0);
        let curr_in = curr.w >= NEAR_W_CLIP;
        let next_in = next.w >= NEAR_W_CLIP;
        if curr_in {
            clipped.push(curr);
            if !next_in {
                let t = (curr.w - NEAR_W_CLIP) / (curr.w - next.w).max(1e-6);
                clipped.push(curr.lerp(next, t.clamp(0.0, 1.0)));
            }
        } else if next_in {
            let t = (NEAR_W_CLIP - curr.w) / (next.w - curr.w).max(1e-6);
            clipped.push(curr.lerp(next, t.clamp(0.0, 1.0)));
        }
    }
    if clipped.len() < 3 {
        return None;
    }
    Some(
        clipped
            .into_iter()
            .map(|c| clip_to_viewport(c, rect))
            .collect(),
    )
}

fn expand_bounds(bounds: &mut Option<Rect>, p: Pos2) {
    match bounds {
        Some(r) => r.extend_with(p),
        None => *bounds = Some(Rect::from_min_max(p, p)),
    }
}

fn draw_shaded_mesh_faces(
    painter: &egui::Painter,
    vp: Mat4,
    rect: Rect,
    cam_pos: Vec3,
    faces: &[Vec<Vec3>],
    rgb: [f32; 3],
    alpha: f32,
    cull_backfaces: bool,
    bounds: &mut Option<Rect>,
) {
    let key_light = Vec3::new(0.45, 0.80, 0.38).normalize();
    let mut sorted: Vec<(f32, Vec<Pos2>, Color32)> = Vec::with_capacity(faces.len());

    for face in faces {
        if face.len() < 3 {
            continue;
        }
        let e1 = face[1] - face[0];
        let e2 = face[2] - face[0];
        let normal = e1.cross(e2);
        let len_sq = normal.length_squared();
        if len_sq < 1e-10 {
            continue;
        }
        let n = normal / len_sq.sqrt();
        let center = face.iter().copied().sum::<Vec3>() / face.len() as f32;

        if cull_backfaces && n.dot(cam_pos - center) <= 0.0 {
            continue;
        }
        let Some(poly) = project_clipped_polygon(vp, rect, face) else {
            continue;
        };
        for &pt in &poly {
            expand_bounds(bounds, pt);
        }
        let ndl = n.dot(key_light).max(0.0);
        let shade = 0.42 + 0.58 * ndl;
        let dist_sq = (cam_pos - center).length_squared();
        sorted.push((dist_sq, poly, to_color32(rgb, shade, alpha)));
    }

    // Painter's algorithm: farthest faces first.
    sorted.sort_by(|a, b| b.0.total_cmp(&a.0));
    for (_, poly, fill) in sorted {
        painter.add(Shape::convex_polygon(poly, fill, Stroke::NONE));
    }
}

fn build_box_faces(xf: &Xform, size: Vec3) -> Vec<Vec<Vec3>> {
    let h = size * 0.5;
    let corners = [
        Vec3::new(-h.x, -h.y, -h.z),
        Vec3::new(h.x, -h.y, -h.z),
        Vec3::new(h.x, h.y, -h.z),
        Vec3::new(-h.x, h.y, -h.z),
        Vec3::new(-h.x, -h.y, h.z),
        Vec3::new(h.x, -h.y, h.z),
        Vec3::new(h.x, h.y, h.z),
        Vec3::new(-h.x, h.y, h.z),
    ]
    .map(|c| xf.pos + xf.rot * c);

    // Outward-facing quads (CCW when viewed from outside).
    let quads = [
        [4, 5, 6, 7], // +Z
        [1, 0, 3, 2], // -Z
        [5, 1, 2, 6], // +X
        [0, 4, 7, 3], // -X
        [7, 6, 2, 3], // +Y
        [0, 1, 5, 4], // -Y
    ];
    quads
        .iter()
        .map(|q| q.iter().map(|&idx| corners[idx]).collect())
        .collect()
}

fn build_cylinder_faces(xf: &Xform, radius: f32, height: f32, segs: usize) -> Vec<Vec<Vec3>> {
    let half_h = height * 0.5;
    let mut faces = Vec::with_capacity(segs + 2);
    let mut top_ring = Vec::with_capacity(segs);
    let mut bot_ring = Vec::with_capacity(segs);

    for i in 0..segs {
        let theta = std::f32::consts::TAU * (i as f32) / (segs as f32);
        let (s, c) = theta.sin_cos();
        let top = xf.pos + xf.rot * Vec3::new(c * radius, s * radius, half_h);
        let bot = xf.pos + xf.rot * Vec3::new(c * radius, s * radius, -half_h);
        top_ring.push(top);
        bot_ring.push(bot);
    }

    for i in 0..segs {
        let j = (i + 1) % segs;
        faces.push(vec![bot_ring[i], bot_ring[j], top_ring[j], top_ring[i]]);
    }
    faces.push(top_ring);
    bot_ring.reverse();
    faces.push(bot_ring);
    faces
}

fn build_cone_faces(xf: &Xform, radius: f32, height: f32, segs: usize) -> Vec<Vec<Vec3>> {
    let apex = xf.pos + xf.rot * Vec3::new(0.0, 0.0, -height);
    let mut faces = Vec::with_capacity(segs + 1);
    let mut base_ring = Vec::with_capacity(segs);

    for i in 0..segs {
        let theta = std::f32::consts::TAU * (i as f32) / (segs as f32);
        let (s, c) = theta.sin_cos();
        base_ring.push(xf.pos + xf.rot * Vec3::new(c * radius, s * radius, 0.0));
    }

    for i in 0..segs {
        let j = (i + 1) % segs;
        faces.push(vec![base_ring[i], base_ring[j], apex]);
    }
    base_ring.reverse();
    faces.push(base_ring);
    faces
}

fn draw_depth_shaded_ring(
    painter: &egui::Painter,
    vp: Mat4,
    rect: Rect,
    cam_pos: Vec3,
    center: Vec3,
    u_axis: Vec3,
    v_axis: Vec3,
    radius: f32,
    rgb: [f32; 3],
    alpha: f32,
    stroke_width: f32,
    bounds: &mut Option<Rect>,
) {
    let center_dist = (cam_pos - center).length().max(0.001);
    for i in 0..RING_SEGMENTS {
        let a0 = std::f32::consts::TAU * (i as f32) / (RING_SEGMENTS as f32);
        let a1 = std::f32::consts::TAU * ((i + 1) as f32) / (RING_SEGMENTS as f32);
        let p0 = center + (u_axis * a0.cos() + v_axis * a0.sin()) * radius;
        let p1 = center + (u_axis * a1.cos() + v_axis * a1.sin()) * radius;
        if let Some([s0, s1]) = project_clipped_segment(vp, rect, p0, p1) {
            expand_bounds(bounds, s0);
            expand_bounds(bounds, s1);
            let mid = (p0 + p1) * 0.5;
            let dist = (cam_pos - mid).length();
            let depth_factor = if dist <= center_dist { 1.0 } else { 0.45 };
            let col = to_color32(rgb, depth_factor, alpha * depth_factor);
            painter.line_segment([s0, s1], Stroke::new(stroke_width, col));
        }
    }
}

fn draw_sphere_billboard(
    painter: &egui::Painter,
    cam: &Camera,
    rect: Rect,
    center: Vec3,
    world_radius: f32,
    rgb: [f32; 3],
    alpha: f32,
    bounds: &mut Option<Rect>,
) {
    let Some(screen_c) = cam.project(rect, center) else {
        return;
    };
    let dist = (cam.pos - center).length().max(0.05);
    let px_radius = ((world_radius / dist) * rect.height() * 0.6).clamp(3.0, rect.height() * 0.5);
    let bb = Rect::from_center_size(screen_c, Vec2::splat(px_radius * 2.0));
    expand_bounds(bounds, bb.min);
    expand_bounds(bounds, bb.max);

    painter.circle_filled(screen_c, px_radius, to_color32(rgb, 0.88, alpha));
    let highlight = screen_c + Vec2::new(-px_radius * 0.28, -px_radius * 0.28);
    painter.circle_filled(
        highlight,
        (px_radius * 0.35).max(1.5),
        to_color32([1.0, 1.0, 1.0], 1.0, alpha * 0.35),
    );
}

fn draw_box_wireframe(
    painter: &egui::Painter,
    vp: Mat4,
    rect: Rect,
    xf: &Xform,
    size: Vec3,
    color: Color32,
    thickness: f32,
    bounds: &mut Option<Rect>,
) {
    let h = size * 0.5;
    let pts = [
        Vec3::new(-h.x, -h.y, -h.z),
        Vec3::new(h.x, -h.y, -h.z),
        Vec3::new(h.x, h.y, -h.z),
        Vec3::new(-h.x, h.y, -h.z),
        Vec3::new(-h.x, -h.y, h.z),
        Vec3::new(h.x, -h.y, h.z),
        Vec3::new(h.x, h.y, h.z),
        Vec3::new(-h.x, h.y, h.z),
    ]
    .map(|p| xf.pos + xf.rot * p);

    let edges = [
        (0, 1), (1, 2), (2, 3), (3, 0),
        (4, 5), (5, 6), (6, 7), (7, 4),
        (0, 4), (1, 5), (2, 6), (3, 7),
    ];
    let stroke = Stroke::new(thickness.clamp(1.0, 12.0), color);
    for (i, j) in edges {
        if let Some([a, b]) = project_clipped_segment(vp, rect, pts[i], pts[j]) {
            expand_bounds(bounds, a);
            expand_bounds(bounds, b);
            painter.line_segment([a, b], stroke);
        }
    }
}

fn draw_textured_adorn_quad(
    painter: &egui::Painter,
    vp: Mat4,
    rect: Rect,
    xf: &Xform,
    size: Vec2,
    tex_id: egui::TextureId,
    tint: Color32,
    bounds: &mut Option<Rect>,
) {
    let hw = size.x * 0.5;
    let hh = size.y * 0.5;
    let world_quad = [
        xf.pos + xf.rot * Vec3::new(-hw, hh, 0.0),
        xf.pos + xf.rot * Vec3::new(hw, hh, 0.0),
        xf.pos + xf.rot * Vec3::new(hw, -hh, 0.0),
        xf.pos + xf.rot * Vec3::new(-hw, -hh, 0.0),
    ];
    let Some(screen_pts) = project_clipped_polygon(vp, rect, &world_quad) else {
        return;
    };
    if screen_pts.len() < 3 {
        return;
    }
    let uvs = [
        Pos2::new(0.0, 0.0),
        Pos2::new(1.0, 0.0),
        Pos2::new(1.0, 1.0),
        Pos2::new(0.0, 1.0),
    ];
    let mut mesh = Mesh::with_texture(tex_id);
    for (idx, &p) in screen_pts.iter().enumerate() {
        expand_bounds(bounds, p);
        let uv = uvs[idx.min(3)];
        mesh.vertices.push(egui::epaint::Vertex {
            pos: p,
            uv,
            color: tint,
        });
    }
    for i in 1..(screen_pts.len() - 1) {
        mesh.indices.push(0);
        mesh.indices.push(i as u32);
        mesh.indices.push((i + 1) as u32);
    }
    painter.add(Shape::mesh(mesh));
}

fn normal_id_axis(id: u32) -> (Vec3, Vec3, Vec3) {
    match id {
        0 => (Vec3::X, Vec3::Y, Vec3::Z),         // Right
        1 => (Vec3::Y, Vec3::Z, Vec3::X),         // Top
        2 => (Vec3::Z, Vec3::X, Vec3::Y),         // Back
        3 => (Vec3::NEG_X, Vec3::Y, Vec3::NEG_Z), // Left
        4 => (Vec3::NEG_Y, Vec3::X, Vec3::Z),     // Bottom
        _ => (Vec3::NEG_Z, Vec3::NEG_X, Vec3::Y), // Front
    }
}

impl Gui {
    pub fn adorn_refs(&self) -> &std::collections::HashSet<Ref> {
        &self.adorn_roots
    }

    pub(super) fn draw_adornments(
        &mut self,
        ctx: &egui::Context,
        d: &Document,
        cam: &Camera,
        rect: Rect,
        store: &mut AssetStore,
        doc_dir: Option<&std::path::Path>,
        painter: &egui::Painter,
    ) {
        self.cache_with.adorn_screen_rects.clear();
        let mut list: Vec<Ref> = self
            .adorn_roots
            .iter()
            .copied()
            .filter(|r| d.exists(*r))
            .collect();
        if !self.adorn_pg.is_empty() {
            if self.adorn_pg_order.is_none() {
                self.adorn_pg_order = Some(match self.adorn_pg_of {
                    Some(pg) => d
                        .subtree(pg)
                        .into_iter()
                        .filter(|r| self.adorn_pg.contains(r))
                        .collect(),
                    None => Vec::new(),
                });
            }
            list.extend(
                self.adorn_pg_order
                    .iter()
                    .flatten()
                    .copied()
                    .filter(|r| d.exists(*r)),
            );
        }

        list.sort_by_key(|&a| (read_always_on_top(d, a), num(d, a, "ZIndex", 0.0) as i32));
        let vp = cam.view_proj(rect);

        for a in list {
            let Some(class) = d.class_of(a) else {
                continue;
            };
            if !boolp(d, a, "Visible", true) {
                continue;
            }
            let transparency = num(d, a, "Transparency", 0.0).clamp(0.0, 1.0);
            let alpha = 1.0 - transparency;
            if alpha <= 0.005 {
                continue;
            }
            let rgb = read_rgb(d, a, "Color3", "Color", [0.05, 0.41, 0.67]);
            let mut bounds: Option<Rect> = None;

            match class.as_str() {
                "BoxHandleAdornment" => {
                    if let Some((base_xf, _)) = resolve_adornee(d, a) {
                        let local = prop_xform(d, a, "CFrame").unwrap_or_else(xform_identity);
                        let xf = compose_xform(&base_xf, &local);
                        let sz = prop_vec3(d, a, "Size").unwrap_or(Vec3::ONE);
                        let faces = build_box_faces(&xf, sz);
                        draw_shaded_mesh_faces(
                            painter, vp, rect, cam.pos, &faces, rgb, alpha, true, &mut bounds,
                        );
                    }
                }
                "SphereHandleAdornment" => {
                    if let Some((base_xf, _)) = resolve_adornee(d, a) {
                        let local = prop_xform(d, a, "CFrame").unwrap_or_else(xform_identity);
                        let xf = compose_xform(&base_xf, &local);
                        let radius = num(d, a, "Radius", 1.0).max(0.01);
                        draw_sphere_billboard(
                            painter, cam, rect, xf.pos, radius, rgb, alpha, &mut bounds,
                        );
                    }
                }
                "CylinderHandleAdornment" => {
                    if let Some((base_xf, _)) = resolve_adornee(d, a) {
                        let local = prop_xform(d, a, "CFrame").unwrap_or_else(xform_identity);
                        let xf = compose_xform(&base_xf, &local);
                        let radius = num(d, a, "Radius", 1.0).max(0.01);
                        let inner_radius = num(d, a, "InnerRadius", 0.0).max(0.0);
                        let height = num(d, a, "Height", 5.0).max(0.01);
                        if inner_radius > 0.01 && height <= 0.25 {
                            draw_depth_shaded_ring(
                                painter,
                                vp,
                                rect,
                                cam.pos,
                                xf.pos,
                                xf.rot.x_axis,
                                xf.rot.y_axis,
                                (radius + inner_radius) * 0.5,
                                rgb,
                                alpha,
                                ((radius - inner_radius).max(0.05) * 18.0).clamp(2.0, 10.0),
                                &mut bounds,
                            );
                        } else {
                            let faces = build_cylinder_faces(&xf, radius, height, CYLINDER_SIDES);
                            draw_shaded_mesh_faces(
                                painter, vp, rect, cam.pos, &faces, rgb, alpha, true, &mut bounds,
                            );
                        }
                    }
                }
                "ConeHandleAdornment" => {
                    if let Some((base_xf, _)) = resolve_adornee(d, a) {
                        let local = prop_xform(d, a, "CFrame").unwrap_or_else(xform_identity);
                        let xf = compose_xform(&base_xf, &local);
                        let radius = num(d, a, "Radius", 0.5).max(0.01);
                        let height = num(d, a, "Height", 2.0).max(0.01);
                        let faces = build_cone_faces(&xf, radius, height, CONE_SIDES);
                        draw_shaded_mesh_faces(
                            painter, vp, rect, cam.pos, &faces, rgb, alpha, true, &mut bounds,
                        );
                    }
                }
                "LineHandleAdornment" => {
                    if let Some((base_xf, _)) = resolve_adornee(d, a) {
                        let local = prop_xform(d, a, "CFrame").unwrap_or_else(xform_identity);
                        let xf = compose_xform(&base_xf, &local);
                        let length = num(d, a, "Length", 5.0);
                        let thickness = num(d, a, "Thickness", 1.0).clamp(1.0, 16.0);
                        let end_pt = xf.pos + xf.rot * Vec3::new(0.0, 0.0, -length);
                        if let Some([p0, p1]) = project_clipped_segment(vp, rect, xf.pos, end_pt) {
                            expand_bounds(&mut bounds, p0);
                            expand_bounds(&mut bounds, p1);
                            painter.line_segment(
                                [p0, p1],
                                Stroke::new(thickness, to_color32(rgb, 1.0, alpha)),
                            );
                        }
                    }
                }
                "ImageHandleAdornment" => {
                    if let Some((base_xf, _)) = resolve_adornee(d, a) {
                        let local = prop_xform(d, a, "CFrame").unwrap_or_else(xform_identity);
                        let xf = compose_xform(&base_xf, &local);
                        let sz = match d
                            .dom
                            .get_by_ref(a)
                            .and_then(|i| i.properties.get(&ustr("Size")))
                        {
                            Some(Variant::Vector2(v)) => Vec2::new(v.x.max(0.05), v.y.max(0.05)),
                            _ => Vec2::splat(1.0),
                        };
                        let img_id = d
                            .dom
                            .get_by_ref(a)
                            .and_then(|i| i.properties.get(&ustr("Image")))
                            .and_then(content_str)
                            .unwrap_or_default();
                        let tint = to_color32(rgb, 1.0, alpha);
                        if let Some((tex_id, _)) = self.texture(ctx, store, doc_dir, &img_id) {
                            draw_textured_adorn_quad(
                                painter, vp, rect, &xf, sz, tex_id, tint, &mut bounds,
                            );
                        } else {
                            let faces = build_box_faces(&xf, Vec3::new(sz.x, sz.y, 0.02));
                            draw_shaded_mesh_faces(
                                painter, vp, rect, cam.pos, &faces, rgb, alpha, false, &mut bounds,
                            );
                        }
                    }
                }
                "SelectionBox" => {
                    if let Some((xf, sz)) = resolve_adornee(d, a) {
                        let line_th = num(d, a, "LineThickness", 0.15) * 18.0;
                        let surf_tr = num(d, a, "SurfaceTransparency", 1.0).clamp(0.0, 1.0);
                        if surf_tr < 0.99 {
                            let srgb = read_rgb(d, a, "SurfaceColor3", "SurfaceColor", rgb);
                            let faces = build_box_faces(&xf, sz);
                            draw_shaded_mesh_faces(
                                painter,
                                vp,
                                rect,
                                cam.pos,
                                &faces,
                                srgb,
                                (1.0 - surf_tr) * alpha,
                                false,
                                &mut bounds,
                            );
                        }
                        draw_box_wireframe(
                            painter,
                            vp,
                            rect,
                            &xf,
                            sz,
                            to_color32(rgb, 1.0, alpha),
                            line_th,
                            &mut bounds,
                        );
                    }
                }
                "SelectionSphere" => {
                    if let Some((xf, sz)) = resolve_adornee(d, a) {
                        let radius = sz.max_element() * 0.5;
                        draw_sphere_billboard(
                            painter, cam, rect, xf.pos, radius, rgb, alpha * 0.45, &mut bounds,
                        );
                    }
                }
                "SelectionPartLasso" => {
                    if let Some(origin) = humanoid_anchor(d, a) {
                        let target = d
                            .dom
                            .get_by_ref(a)
                            .and_then(|i| i.properties.get(&ustr("Part")))
                            .and_then(|v| match v {
                                Variant::Ref(r) if r.is_some() => prop_xform(d, *r, "CFrame").map(|x| x.pos),
                                _ => None,
                            });
                        if let Some(dst) = target {
                            if let Some([p0, p1]) = project_clipped_segment(vp, rect, origin, dst) {
                                expand_bounds(&mut bounds, p0);
                                expand_bounds(&mut bounds, p1);
                                painter.line_segment(
                                    [p0, p1],
                                    Stroke::new(2.5, to_color32(rgb, 1.0, alpha)),
                                );
                            }
                        }
                    }
                }
                "SelectionPointLasso" => {
                    if let Some(origin) = humanoid_anchor(d, a) {
                        if let Some(dst) = prop_vec3(d, a, "Point") {
                            if let Some([p0, p1]) = project_clipped_segment(vp, rect, origin, dst) {
                                expand_bounds(&mut bounds, p0);
                                expand_bounds(&mut bounds, p1);
                                painter.line_segment(
                                    [p0, p1],
                                    Stroke::new(2.5, to_color32(rgb, 1.0, alpha)),
                                );
                            }
                        }
                    }
                }
                "SurfaceSelection" => {
                    if let Some((xf, sz)) = resolve_adornee(d, a) {
                        let face_id = prop_enum(d, a, "TargetSurface").unwrap_or(1);
                        let (n_ax, u_ax, v_ax) = normal_id_axis(face_id);
                        let h = sz * 0.5;
                        let offset = (n_ax * h).length();
                        let u_len = (u_ax * h).length();
                        let v_len = (v_ax * h).length();
                        let c = xf.pos + xf.rot * (n_ax * offset);
                        let u = xf.rot * (u_ax * u_len);
                        let v = xf.rot * (v_ax * v_len);
                        let quad = vec![c - u - v, c + u - v, c + u + v, c - u + v];
                        if let Some(poly) = project_clipped_polygon(vp, rect, &quad) {
                            for &pt in &poly {
                                expand_bounds(&mut bounds, pt);
                            }
                            painter.add(Shape::convex_polygon(
                                poly,
                                to_color32(rgb, 1.0, alpha * 0.35),
                                Stroke::new(2.0, to_color32(rgb, 1.0, alpha)),
                            ));
                        }
                    }
                }
                "FloorWire" => {
                    let from_pt = d
                        .dom
                        .get_by_ref(a)
                        .and_then(|i| i.properties.get(&ustr("From")))
                        .and_then(|v| match v {
                            Variant::Ref(r) if r.is_some() => prop_xform(d, *r, "CFrame").map(|x| x.pos),
                            _ => None,
                        });
                    let to_pt = d
                        .dom
                        .get_by_ref(a)
                        .and_then(|i| i.properties.get(&ustr("To")))
                        .and_then(|v| match v {
                            Variant::Ref(r) if r.is_some() => prop_xform(d, *r, "CFrame").map(|x| x.pos),
                            _ => None,
                        });
                    if let (Some(p_from), Some(p_to)) = (from_pt, to_pt) {
                        if let Some([s0, s1]) = project_clipped_segment(vp, rect, p_from, p_to) {
                            expand_bounds(&mut bounds, s0);
                            expand_bounds(&mut bounds, s1);
                            painter.line_segment(
                                [s0, s1],
                                Stroke::new(2.0, to_color32(rgb, 1.0, alpha)),
                            );
                        }
                    }
                }
                "Handles" => {
                    if let Some((xf, sz)) = resolve_adornee(d, a) {
                        let style = prop_enum(d, a, "Style").unwrap_or(0);
                        let faces_mask = match d
                            .dom
                            .get_by_ref(a)
                            .and_then(|i| i.properties.get(&ustr("Faces")))
                        {
                            Some(Variant::Faces(f)) => f.bits(),
                            _ => 0b11_1111,
                        };
                        let h = sz * 0.5;
                        for fid in 0..6u32 {
                            if (faces_mask & (1u8 << fid)) == 0 {
                                continue;
                            }
                            let (n_ax, _, _) = normal_id_axis(fid);
                            let world_dir = xf.rot * n_ax;
                            let base_off = (n_ax * h).length() + 0.35;
                            let start = xf.pos + world_dir * base_off;
                            let tip = start + world_dir * 2.2;
                            if style == 1 {
                                // Movement arrows
                                if let Some([p0, p1]) = project_clipped_segment(vp, rect, start, tip) {
                                    expand_bounds(&mut bounds, p0);
                                    expand_bounds(&mut bounds, p1);
                                    painter.line_segment(
                                        [p0, p1],
                                        Stroke::new(3.0, to_color32(rgb, 1.0, alpha)),
                                    );
                                }
                                draw_sphere_billboard(
                                    painter,
                                    cam,
                                    rect,
                                    tip,
                                    HANDLE_DEFAULT_RADIUS * 0.7,
                                    rgb,
                                    alpha,
                                    &mut bounds,
                                );
                            } else {
                                // Resize spheres
                                draw_sphere_billboard(
                                    painter,
                                    cam,
                                    rect,
                                    start + world_dir * 0.8,
                                    HANDLE_DEFAULT_RADIUS,
                                    rgb,
                                    alpha,
                                    &mut bounds,
                                );
                            }
                        }
                    }
                }
                "ArcHandles" => {
                    if let Some((xf, sz)) = resolve_adornee(d, a) {
                        let axes_mask = match d
                            .dom
                            .get_by_ref(a)
                            .and_then(|i| i.properties.get(&ustr("Axes")))
                        {
                            Some(Variant::Axes(ax)) => ax.bits(),
                            _ => 0b111,
                        };
                        let radius = sz.max_element() * 0.65 + 1.0;
                        let specs = [
                            (1u8 << 0, xf.rot.y_axis, xf.rot.z_axis, [0.95, 0.25, 0.25]),
                            (1u8 << 1, xf.rot.x_axis, xf.rot.z_axis, [0.25, 0.88, 0.32]),
                            (1u8 << 2, xf.rot.x_axis, xf.rot.y_axis, [0.25, 0.52, 0.96]),
                        ];
                        for (bit, u, v, col) in specs {
                            if (axes_mask & bit) != 0 {
                                draw_depth_shaded_ring(
                                    painter, vp, rect, cam.pos, xf.pos, u, v, radius, col, alpha,
                                    2.5, &mut bounds,
                                );
                            }
                        }
                    }
                }
                _ => {}
            }

            if let Some(b) = bounds {
                self.cache_with.adorn_screen_rects.push(b);
            }
        }
    }
}
