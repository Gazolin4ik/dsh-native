use std::collections::HashSet;
use std::sync::OnceLock;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use dsh_core::{
    ChatMessage, DshPaths, MessageBlock, Role, Session, SessionSummary, WorkspaceInfo,
    WorkspaceRegistry, append_turn, create_session, load_session, load_session_summaries,
    load_workspace_registry,
};
use dsh_host::{
    ApiMessage, ChatEvent, LlmConfig, ToolCall, discover_llm_config, run_turn,
};
use eframe::egui::{
    self, Color32, FontData, FontDefinitions, FontFamily, FontId, Rect, RichText, Sense,
    Stroke, StrokeKind, TextFormat, TextStyle, ViewportCommand, pos2, text::LayoutJob, vec2,
};

// Тёплая нейтрально-графитовая палитра, откалиброванная по оригинальному DSH
// Сайдбар слегка светлее основной области, как в оригинале
const BG: Color32 = Color32::from_rgb(21, 21, 20);
const SIDEBAR: Color32 = Color32::from_rgb(28, 28, 27);
const BORDER: Color32 = Color32::from_rgb(42, 42, 40);
const COMPOSER: Color32 = Color32::from_rgb(38, 38, 37);
const COMPOSER_BORDER: Color32 = Color32::from_rgb(56, 56, 54);
const NEW_SESSION_BG: Color32 = Color32::from_rgb(70, 72, 76);
const NEW_SESSION_HOVER: Color32 = Color32::from_rgb(80, 82, 87);
const NEW_SESSION_BORDER: Color32 = Color32::from_rgb(104, 107, 113);
const ROW_ACTIVE: Color32 = Color32::from_rgb(45, 45, 43);
const ROW_HOVER: Color32 = Color32::from_rgb(39, 39, 37);
const ROW_BORDER: Color32 = Color32::from_rgb(62, 62, 59);
const CARD_USER: Color32 = Color32::from_rgb(40, 40, 39);
const CARD_ENV: Color32 = Color32::from_rgb(31, 31, 30);
const CODE_BG: Color32 = Color32::from_rgb(46, 46, 45);
const ACCENT: Color32 = Color32::from_rgb(96, 152, 238);
const REASONING_ACCENT: Color32 = Color32::from_rgb(132, 154, 255);
const FOLDER_ACTIVE: Color32 = Color32::from_rgb(96, 156, 240);
const BADGE_BG: Color32 = Color32::from_rgb(48, 57, 71);
const BADGE_BORDER: Color32 = Color32::from_rgb(68, 79, 96);
const BADGE_TEXT: Color32 = Color32::from_rgb(178, 198, 224);
const MUTED: Color32 = Color32::from_rgb(152, 152, 148);
const TEXT_DIM: Color32 = Color32::from_rgb(212, 212, 209);
const TEXT: Color32 = Color32::from_rgb(236, 236, 234);

// Геометрия и типографика
const SIDEBAR_WIDTH: f32 = 278.0;
const TOP_BAR_HEIGHT: f32 = 44.0;
const COMPOSER_WIDTH: f32 = 680.0;
const MESSAGE_COL_WIDTH: f32 = 680.0;
const BODY_SIZE: f32 = 14.0;
const BODY_LINE_HEIGHT: f32 = 21.5;

fn semibold_family() -> FontFamily {
    FontFamily::Name("semibold".into())
}

fn italic_family() -> FontFamily {
    FontFamily::Name("italic".into())
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum ChatTab {
    Chat,
    Trajectory,
}

#[derive(Clone, Copy)]
#[allow(dead_code)]
enum Icon {
    Grid,
    Puzzle,
    Sparkle,
    Clock,
    MoreGrid,
    Search,
    Sliders,
    Plus,
    NewChat,
    Folder,
    FolderOpen,
    FolderPlus,
    ChevronDown,
    ChevronRight,
    ModeAgent,
    DocPpt,
    DocWord,
    DocExcel,
    Settings,
    Wrench,
    Smartphone,
    SidebarLeft,
    SidebarRight,
    Database,
    ArrowUp,
    Stop,
    Close,
    Maximize,
    Minimize,
    Shield,
    MenuLines,
    MoreDots,
    Copy,
    ThumbUp,
    ThumbDown,
    Branch,
    Github,
    Image,
    FileDoc,
}

enum CaptionIcon {
    Minimize,
    Maximize,
    Restore,
    Close,
}

fn paint_caption_icon(painter: &egui::Painter, rect: Rect, icon: CaptionIcon, color: Color32) {
    let ppp = painter.ctx().pixels_per_point();
    let stroke_px = (1.0 * ppp).round().max(1.0);
    let sw = stroke_px / ppp;
    let snap_edge = |v: f32| (v * ppp).round() / ppp;
    let snap_line = |v: f32| {
        if (stroke_px as i32) % 2 == 0 {
            (v * ppp).round() / ppp
        } else {
            ((v * ppp - 0.5).round() + 0.5) / ppp
        }
    };

    let c = rect.center();
    let total = (10.0 * ppp).round() / ppp;
    let x0 = snap_edge(c.x - total * 0.5);
    let y0 = snap_edge(c.y - total * 0.5);
    let x1 = x0 + total;
    let y1 = y0 + total;

    match icon {
        CaptionIcon::Minimize => {
            let ym = snap_line(c.y);
            painter.rect_filled(
                Rect::from_min_max(pos2(x0, ym - sw * 0.5), pos2(x1, ym + sw * 0.5)),
                0.0,
                color,
            );
        }
        CaptionIcon::Maximize => {
            painter.rect_stroke(
                Rect::from_min_max(pos2(x0, y0), pos2(x1, y1)),
                0.0,
                Stroke::new(sw, color),
                StrokeKind::Inside,
            );
        }
        CaptionIcon::Restore => {
            let off = (2.0 * ppp).round().max(2.0) / ppp;
            let box_s = total - off;
            let front = Rect::from_min_size(pos2(x0, y0 + off), vec2(box_s, box_s));
            let back = front.translate(vec2(off, -off));

            // Задний квадрат — 4 прямоугольные грани без заливки фоном (работает и на hover)
            painter.rect_filled(Rect::from_min_max(back.min, pos2(back.left() + sw, front.top() + sw)), 0.0, color);
            painter.rect_filled(Rect::from_min_max(back.min, pos2(back.right(), back.top() + sw)), 0.0, color);
            painter.rect_filled(Rect::from_min_max(pos2(back.right() - sw, back.top()), back.max), 0.0, color);
            painter.rect_filled(Rect::from_min_max(pos2(front.right() - sw, back.bottom() - sw), back.max), 0.0, color);

            // Передний квадрат
            painter.rect_stroke(front, 0.0, Stroke::new(sw, color), StrokeKind::Inside);
        }
        CaptionIcon::Close => {
            let st = Stroke::new(sw, color);
            painter.line_segment([pos2(x0, y0), pos2(x1, y1)], st);
            painter.line_segment([pos2(x0, y1), pos2(x1, y0)], st);
        }
    }
}

fn paint_sidebar_icon(painter: &egui::Painter, c: egui::Pos2, color: Color32, right_side: bool) {
    let ppp = painter.ctx().pixels_per_point();
    let stroke_px = (1.0 * ppp).round().max(1.0);
    let sw = stroke_px / ppp;
    let snap_edge = |v: f32| (v * ppp).round() / ppp;

    let w = (13.0 * ppp).round() / ppp;
    let h = (12.0 * ppp).round() / ppp;
    let rect = Rect::from_min_size(
        pos2(snap_edge(c.x - w * 0.5), snap_edge(c.y - h * 0.5)),
        vec2(w, h),
    );
    painter.rect_stroke(rect, 0.0, Stroke::new(sw, color), StrokeKind::Inside);

    let pane = (w * 0.30 * ppp).round().max(stroke_px * 3.0) / ppp;
    let div_x = if right_side {
        snap_edge(rect.right() - pane)
    } else {
        snap_edge(rect.left() + pane - sw)
    };
    painter.rect_filled(
        Rect::from_min_max(pos2(div_x, rect.top()), pos2(div_x + sw, rect.bottom())),
        0.0,
        color,
    );
}

fn paint_icon(painter: &egui::Painter, rect: Rect, icon: Icon, color: Color32) {
    let c = rect.center();
    let s = rect.width().min(rect.height()) * 0.5;
    let stroke = Stroke::new(1.4, color);
    let thin = Stroke::new(1.25, color);

    match icon {
        Icon::Grid => {
            let st = Stroke::new(1.25, color);
            let gap = s * 0.16;
            let box_s = s * 0.65;
            for dx in [-1.0, 1.0] {
                for dy in [-1.0, 1.0] {
                    let min = pos2(
                        c.x + if dx < 0.0 { -gap - box_s } else { gap },
                        c.y + if dy < 0.0 { -gap - box_s } else { gap },
                    );
                    painter.rect_stroke(
                        Rect::from_min_size(min, vec2(box_s, box_s)),
                        1.0,
                        st,
                        StrokeKind::Middle,
                    );
                }
            }
        }
        Icon::Puzzle => {
            // 4 плавных переплетённых лепестка (клеверный узел с C4-симметрией и реальными зазорами)
            let ppp = painter.ctx().pixels_per_point();
            let cs = pos2((c.x * ppp).round() / ppp, (c.y * ppp).round() / ppp);

            let stroke_w = 1.25_f32;
            let st = Stroke::new(stroke_w, color);

            // Один лепесток (k = 0, направлен вверх) в нормализованных координатах [-1, 1]
            let d = 0.24_f32;  // полуширина области пересечений (±d, ±d)
            let l = 0.84_f32;  // вылет вершины лепестка
            let qx = 0.18_f32; // лёгкий прогиб внутренней стенки к центру
            let p1 = (0.33_f32, 0.58_f32);
            let p2 = (0.50_f32, 0.84_f32);

            // Полилиния лепестка: SW(-d,+d) -> NW(-d,-d) -> (0,-l) -> NE(+d,-d)
            let mut base = Vec::with_capacity(39);
            let inner_steps = 10;
            for i in 0..=inner_steps {
                let t = i as f32 / inner_steps as f32;
                base.push(quad_bezier((-d, d), (-qx, 0.0), (-d, -d), t));
            }
            let arch_steps = 14;
            for i in 1..=arch_steps {
                let t = i as f32 / arch_steps as f32;
                base.push(cubic_bezier((-d, -d), (-p1.0, -p1.1), (-p2.0, -p2.1), (0.0, -l), t));
            }
            for i in 1..=arch_steps {
                let t = i as f32 / arch_steps as f32;
                base.push(cubic_bezier((0.0, -l), (p2.0, -p2.1), (p1.0, -p1.1), (d, -d), t));
            }

            // Подрезка обоих концов по длине дуги (без обводки фоном)
            let visible_gap = 0.50_f32;
            let trim_len = (stroke_w * 0.5 + visible_gap) / s;

            let trim_front = |pts: &[(f32, f32)], target: f32| -> Vec<(f32, f32)> {
                let mut acc = 0.0_f32;
                for i in 0..pts.len().saturating_sub(1) {
                    let (a, b) = (pts[i], pts[i + 1]);
                    let seg = (b.0 - a.0).hypot(b.1 - a.1);
                    if acc + seg >= target && seg > 1e-5 {
                        let f = (target - acc) / seg;
                        let mut out = Vec::with_capacity(pts.len() - i);
                        out.push((a.0 + (b.0 - a.0) * f, a.1 + (b.1 - a.1) * f));
                        out.extend_from_slice(&pts[i + 1..]);
                        return out;
                    }
                    acc += seg;
                }
                pts.to_vec()
            };

            let mut trimmed = trim_front(&base, trim_len);
            trimmed.reverse();
            let mut trimmed = trim_front(&trimmed, trim_len);
            trimmed.reverse();

            for k in 0..4 {
                let angle = (k as f32) * std::f32::consts::FRAC_PI_2;
                let (ca, sa) = (angle.cos(), angle.sin());
                let pts: Vec<_> = trimmed
                    .iter()
                    .map(|&(x, y)| pos2(cs.x + (x * ca - y * sa) * s, cs.y + (x * sa + y * ca) * s))
                    .collect();
                painter.add(egui::Shape::line(pts, st));
            }
        }
        Icon::Sparkle => {
            let r_out = s * 0.84;
            let r_in = s * 0.24;
            let pts = vec![
                pos2(c.x, c.y - r_out),
                pos2(c.x + r_in, c.y - r_in),
                pos2(c.x + r_out, c.y),
                pos2(c.x + r_in, c.y + r_in),
                pos2(c.x, c.y + r_out),
                pos2(c.x - r_in, c.y + r_in),
                pos2(c.x - r_out, c.y),
                pos2(c.x - r_in, c.y - r_in),
            ];
            painter.add(egui::Shape::closed_line(pts, thin));
        }
        Icon::Clock => {
            painter.circle_stroke(c, s * 0.78, thin);
            painter.line_segment([c, pos2(c.x, c.y - s * 0.44)], thin);
            painter.line_segment([c, pos2(c.x + s * 0.32, c.y + s * 0.16)], thin);
        }
        Icon::MoreGrid => {
            // 3 квадратика (ЛВ, ЛН, ПН) и «+» в ПРАВОМ ВЕРХНЕМ углу
            let st = Stroke::new(1.25, color);
            let gap = s * 0.16;
            let box_s = s * 0.65;
            for (dx, dy) in [(-1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)] {
                let min = pos2(
                    c.x + if dx < 0.0 { -gap - box_s } else { gap },
                    c.y + if dy < 0.0 { -gap - box_s } else { gap },
                );
                painter.rect_stroke(
                    Rect::from_min_size(min, vec2(box_s, box_s)),
                    1.0,
                    st,
                    StrokeKind::Middle,
                );
            }
            let pc = pos2(c.x + gap + box_s * 0.5, c.y - gap - box_s * 0.5);
            let pr = box_s * 0.52;
            painter.line_segment([pos2(pc.x - pr, pc.y), pos2(pc.x + pr, pc.y)], st);
            painter.line_segment([pos2(pc.x, pc.y - pr), pos2(pc.x, pc.y + pr)], st);
        }
        Icon::Search => {
            let center = pos2(c.x - s * 0.12, c.y - s * 0.12);
            let r = s * 0.56;
            painter.circle_stroke(center, r, thin);
            painter.line_segment(
                [
                    pos2(center.x + r * 0.7, center.y + r * 0.7),
                    pos2(c.x + s * 0.8, c.y + s * 0.8),
                ],
                thin,
            );
        }
        Icon::Sliders => {
            for (i, knob_x) in [-0.26_f32, 0.28].iter().enumerate() {
                let y = c.y + if i == 0 { -s * 0.34 } else { s * 0.34 };
                painter.line_segment([pos2(c.x - s * 0.78, y), pos2(c.x + s * 0.78, y)], thin);
                let kc = pos2(c.x + s * knob_x, y);
                painter.circle_filled(kc, 2.25, SIDEBAR);
                painter.circle_stroke(kc, 2.25, thin);
            }
        }
        Icon::Plus => {
            let r = s * 0.62;
            painter.line_segment([pos2(c.x - r, c.y), pos2(c.x + r, c.y)], stroke);
            painter.line_segment([pos2(c.x, c.y - r), pos2(c.x, c.y + r)], stroke);
        }
        Icon::NewChat => {
            let ppp = painter.ctx().pixels_per_point();
            let bar_px = (1.5 * ppp).round().max(1.0);
            // Чётная толщина (2px) -> центр на границе пикселя, нечётная (1, 3px) -> на середине
            let snap_c = |v: f32| {
                if (bar_px as i32) % 2 == 0 {
                    (v * ppp).round() / ppp
                } else {
                    ((v * ppp - 0.5).round() + 0.5) / ppp
                }
            };
            let cs = pos2(snap_c(c.x), snap_c(c.y));

            // 1. Внешнее облачко с выраженным зазором (108°..145°) и мягким хвостиком влево-вниз
            let r = s * 0.77;
            let start_deg = 145.0_f32;
            let end_deg = 468.0_f32; // обход по часовой до 108°
            let steps = 32;
            let mut pts = Vec::with_capacity(steps + 6);
            for i in 0..=steps {
                let deg = start_deg + (end_deg - start_deg) * (i as f32 / steps as f32);
                let rad = deg.to_radians();
                pts.push(pos2(cs.x + rad.cos() * r, cs.y + rad.sin() * r));
            }
            // Нижняя полка почти горизонтально влево -> скруглённый кончик -> возврат в 145°
            let q0 = (-0.86_f32, 0.95_f32);
            let q1 = (-1.12_f32, 0.95_f32);
            let q2 = (-0.98_f32, 0.79_f32);
            for i in 0..=4 {
                let t = i as f32 / 4.0;
                let (ux, uy) = quad_bezier(q0, q1, q2, t);
                pts.push(pos2(cs.x + ux * r, cs.y + uy * r));
            }
            painter.add(egui::Shape::closed_line(pts, Stroke::new(1.3, color)));

            // 2. Симметричный крупный «+» по физической сетке пикселей
            let mut arm_px = (s * 0.72 * ppp).round().max(bar_px + 2.0) as i32;
            if (arm_px - bar_px as i32) % 2 != 0 {
                arm_px += 1;
            }
            let bar_t = bar_px / ppp;
            let arm_l = arm_px as f32 / ppp;
            painter.rect_filled(Rect::from_center_size(cs, vec2(arm_l, bar_t)), 0.0, color);
            painter.rect_filled(Rect::from_center_size(cs, vec2(bar_t, arm_l)), 0.0, color);
        }
        Icon::FolderOpen => {
            let left = c.x - s * 0.80;
            let right = c.x + s * 0.78;
            let top = c.y - s * 0.52;
            let bottom = c.y + s * 0.56;
            let flap_y = c.y - s * 0.04;
            let back = vec![
                pos2(left, bottom),
                pos2(left, top + s * 0.08),
                pos2(left + s * 0.08, top),
                pos2(c.x - s * 0.16, top),
                pos2(c.x + s * 0.06, top + s * 0.22),
                pos2(right - s * 0.18, top + s * 0.22),
                pos2(right - s * 0.10, top + s * 0.30),
                pos2(right - s * 0.10, flap_y),
            ];
            painter.add(egui::Shape::line(back, thin));
            let flap = vec![
                pos2(left, bottom),
                pos2(left + s * 0.18, flap_y),
                pos2(right + s * 0.04, flap_y),
                pos2(right - s * 0.14, bottom),
            ];
            painter.add(egui::Shape::closed_line(flap, thin));
        }
        Icon::Folder => {
            // Мягкая контурная папка (используется и для активной синей)
            let left = c.x - s * 0.8;
            let right = c.x + s * 0.8;
            let top = c.y - s * 0.62;
            let bottom = c.y + s * 0.62;
            let pts = vec![
                pos2(left, top + s * 0.12),
                pos2(left + s * 0.12, top),
                pos2(c.x - s * 0.16, top),
                pos2(c.x + s * 0.06, top + s * 0.24),
                pos2(right - s * 0.12, top + s * 0.24),
                pos2(right, top + s * 0.36),
                pos2(right, bottom - s * 0.12),
                pos2(right - s * 0.12, bottom),
                pos2(left + s * 0.12, bottom),
                pos2(left, bottom - s * 0.12),
            ];
            painter.add(egui::Shape::closed_line(pts, thin));
        }
        Icon::FolderPlus => {
            // Папка с плюсиком в верхнем правом углу
            let left = c.x - s * 0.82;
            let right = c.x + s * 0.72;
            let top = c.y - s * 0.56;
            let bottom = c.y + s * 0.66;
            let pts = vec![
                pos2(left, top),
                pos2(c.x - s * 0.18, top),
                pos2(c.x + s * 0.04, top + s * 0.22),
                pos2(c.x + s * 0.26, top + s * 0.22),
            ];
            painter.line_segment([pts[0], pts[1]], thin);
            painter.line_segment([pts[1], pts[2]], thin);
            painter.line_segment([pts[2], pts[3]], thin);
            painter.line_segment([pts[0], pos2(left, bottom)], thin);
            painter.line_segment([pos2(left, bottom), pos2(right, bottom)], thin);
            painter.line_segment([pos2(right, bottom), pos2(right, c.y + s * 0.08)], thin);
            let pc = pos2(c.x + s * 0.58, c.y - s * 0.36);
            let pr = s * 0.3;
            painter.line_segment([pos2(pc.x - pr, pc.y), pos2(pc.x + pr, pc.y)], stroke);
            painter.line_segment([pos2(pc.x, pc.y - pr), pos2(pc.x, pc.y + pr)], stroke);
        }
        Icon::ChevronDown => {
            let w = s * 0.44;
            let h = s * 0.24;
            painter.line_segment([pos2(c.x - w, c.y - h), pos2(c.x, c.y + h)], thin);
            painter.line_segment([pos2(c.x, c.y + h), pos2(c.x + w, c.y - h)], thin);
        }
        Icon::ChevronRight => {
            let w = s * 0.24;
            let h = s * 0.44;
            painter.line_segment([pos2(c.x - w, c.y - h), pos2(c.x + w, c.y)], thin);
            painter.line_segment([pos2(c.x + w, c.y), pos2(c.x - w, c.y + h)], thin);
        }
        Icon::ModeAgent => {
            // Тесная пирамида из 3 колец с внешней огибающей дугой
            let ring_c = pos2(c.x, c.y + s * 0.08);
            let ring_r = s * 0.42;
            let node_r = s * 0.29;
            painter.circle_stroke(ring_c, s * 0.54, thin);
            for deg in [-90.0_f32, 30.0, 150.0] {
                let rad = deg.to_radians();
                let nc = pos2(ring_c.x + rad.cos() * ring_r, ring_c.y + rad.sin() * ring_r);
                painter.circle_filled(nc, node_r, BG);
                painter.circle_stroke(nc, node_r, thin);
            }
        }
        Icon::DocPpt => {
            let screen = Rect::from_center_size(pos2(c.x, c.y - s * 0.12), vec2(s * 1.44, s * 0.88));
            painter.rect_stroke(screen, 1.3, thin, StrokeKind::Middle);
            painter.line_segment(
                [
                    pos2(screen.left() - s * 0.16, screen.top()),
                    pos2(screen.right() + s * 0.16, screen.top()),
                ],
                stroke,
            );
            let apex = pos2(c.x, screen.bottom());
            painter.line_segment([apex, pos2(c.x - s * 0.34, c.y + s * 0.68)], thin);
            painter.line_segment([apex, pos2(c.x + s * 0.34, c.y + s * 0.68)], thin);
        }
        Icon::DocWord => {
            // Лист документа с загнутым правым верхним уголком и короткой верхней строчкой
            let r = Rect::from_center_size(c, vec2(s * 1.24, s * 1.54));
            let fold = s * 0.44;
            let page = vec![
                pos2(r.left(), r.top()),
                pos2(r.right() - fold, r.top()),
                pos2(r.right(), r.top() + fold),
                pos2(r.right(), r.bottom()),
                pos2(r.left(), r.bottom()),
            ];
            painter.add(egui::Shape::closed_line(page, thin));
            painter.add(egui::Shape::line(
                vec![
                    pos2(r.right() - fold, r.top()),
                    pos2(r.right() - fold, r.top() + fold),
                    pos2(r.right(), r.top() + fold),
                ],
                thin,
            ));
            let x_l = r.left() + s * 0.24;
            let x_r = r.right() - s * 0.24;
            painter.line_segment(
                [pos2(x_l, r.top() + s * 0.48), pos2(r.right() - fold - s * 0.14, r.top() + s * 0.48)],
                thin,
            );
            painter.line_segment(
                [pos2(x_l, r.top() + s * 0.84), pos2(x_r, r.top() + s * 0.84)],
                thin,
            );
            painter.line_segment(
                [pos2(x_l, r.top() + s * 1.18), pos2(x_r, r.top() + s * 1.18)],
                thin,
            );
        }
        Icon::DocExcel => {
            // Полноценная сетка 3×3
            let r = Rect::from_center_size(c, vec2(s * 1.46, s * 1.38));
            painter.rect_stroke(r, 1.1, thin, StrokeKind::Middle);
            for i in 1..3 {
                let f = i as f32 / 3.0;
                let vx = r.left() + r.width() * f;
                painter.line_segment([pos2(vx, r.top()), pos2(vx, r.bottom())], thin);
                let hy = r.top() + r.height() * f;
                painter.line_segment([pos2(r.left(), hy), pos2(r.right(), hy)], thin);
            }
        }
        Icon::Settings => {
            // Замкнутый 6-зубчатый контур шестерёнки вместо «солнца»
            let st = Stroke::new(1.3, color);
            let r_out = s * 0.84;
            let r_in = s * 0.62;
            let r_valley = s * 0.58;
            let mut pts = Vec::with_capacity(30);
            for i in 0..6 {
                let base_deg = -90.0 + i as f32 * 60.0;
                for (d_deg, rad) in [
                    (-30.0_f32, r_valley),
                    (-18.0, r_in),
                    (-12.0, r_out),
                    (12.0, r_out),
                    (18.0, r_in),
                ] {
                    let a = (base_deg + d_deg).to_radians();
                    pts.push(pos2(c.x + a.cos() * rad, c.y + a.sin() * rad));
                }
            }
            painter.add(egui::Shape::closed_line(pts, st));
            painter.circle_stroke(c, s * 0.29, st);
        }
        Icon::Wrench => {
            // Полый гаечный ключ (силуэт Lucide Wrench) под 45°
            let st = Stroke::new(1.3, color);
            let inv_s2 = std::f32::consts::FRAC_1_SQRT_2;
            let u = vec2(inv_s2, -inv_s2); // вверх-вправо к зеву
            let n = vec2(inv_s2, inv_s2);
            let wp = |au: f32, an: f32| c + u * (au * s) + n * (an * s);

            let head_u = 0.30_f32;
            let r_h = 0.45_f32;
            let r_t = 0.20_f32;
            let mut pts = Vec::with_capacity(32);

            // Внутренний вырез зева
            pts.push(wp(0.65, -0.18));
            pts.push(wp(0.32, -0.18));
            pts.push(wp(0.24, -0.10));
            pts.push(wp(0.24, 0.10));
            pts.push(wp(0.32, 0.18));
            pts.push(wp(0.65, 0.18));

            // Нижняя внешняя дуга головки
            for i in 0..=8 {
                let deg = 28.0 + (153.6 - 28.0) * (i as f32 / 8.0);
                let a = deg.to_radians();
                pts.push(wp(head_u + a.cos() * r_h, a.sin() * r_h));
            }
            // Рукоятка и закруглённый хвост
            for i in 0..=6 {
                let deg = 90.0 + 180.0 * (i as f32 / 6.0);
                let a = deg.to_radians();
                pts.push(wp(-0.62 + a.cos() * r_t, a.sin() * r_t));
            }
            // Верхняя внешняя дуга головки
            for i in 0..=8 {
                let deg = 206.4 + (332.0 - 206.4) * (i as f32 / 8.0);
                let a = deg.to_radians();
                pts.push(wp(head_u + a.cos() * r_h, a.sin() * r_h));
            }
            painter.add(egui::Shape::closed_line(pts, st));
        }
        Icon::Smartphone => {
            let st = Stroke::new(1.3, color);
            let r = Rect::from_center_size(c, vec2(s * 1.12, s * 1.56));
            painter.rect_stroke(r, 2.3, st, StrokeKind::Middle);
            // Короткая полоска динамика сверху и индикатор снизу
            painter.line_segment(
                [pos2(c.x - s * 0.12, r.top() + s * 0.22), pos2(c.x + s * 0.12, r.top() + s * 0.22)],
                st,
            );
            painter.line_segment(
                [pos2(c.x - s * 0.20, r.bottom() - s * 0.25), pos2(c.x + s * 0.20, r.bottom() - s * 0.25)],
                st,
            );
        }
        Icon::SidebarLeft => paint_sidebar_icon(painter, c, color, false),
        Icon::SidebarRight => paint_sidebar_icon(painter, c, color, true),
        Icon::Database => {
            let st = Stroke::new(1.15, color);
            let rx = s * 0.66;
            let ry = s * 0.25;
            let top_y = c.y - s * 0.44;
            let mid_y = c.y;
            let bot_y = c.y + s * 0.44;
            let arc_pts = |cy: f32, start_deg: f32, end_deg: f32| -> Vec<_> {
                (0..=10)
                    .map(|i| {
                        let a = (start_deg + (end_deg - start_deg) * (i as f32 / 10.0)).to_radians();
                        pos2(c.x + a.cos() * rx, cy + a.sin() * ry)
                    })
                    .collect()
            };
            painter.add(egui::Shape::closed_line(arc_pts(top_y, 0.0, 360.0), st));
            painter.add(egui::Shape::line(arc_pts(mid_y, 0.0, 180.0), st));
            painter.add(egui::Shape::line(arc_pts(bot_y, 0.0, 180.0), st));
            painter.line_segment([pos2(c.x - rx, top_y), pos2(c.x - rx, bot_y)], st);
            painter.line_segment([pos2(c.x + rx, top_y), pos2(c.x + rx, bot_y)], st);
        }
        Icon::ArrowUp => {
            let h = s * 0.56;
            let w = s * 0.44;
            let st = Stroke::new(1.85, color);
            painter.line_segment([pos2(c.x, c.y + h), pos2(c.x, c.y - h)], st);
            painter.line_segment([pos2(c.x - w, c.y - h + w), pos2(c.x, c.y - h)], st);
            painter.line_segment([pos2(c.x + w, c.y - h + w), pos2(c.x, c.y - h)], st);
        }
        Icon::Stop => {
            let r = Rect::from_center_size(c, vec2(s * 0.88, s * 0.88));
            painter.rect_filled(r, 2.0, color);
        }
        Icon::Close => {
            let r = s * 0.52;
            painter.line_segment([pos2(c.x - r, c.y - r), pos2(c.x + r, c.y + r)], thin);
            painter.line_segment([pos2(c.x + r, c.y - r), pos2(c.x - r, c.y + r)], thin);
        }
        Icon::Maximize => {
            let r = Rect::from_center_size(c, vec2(s * 1.05, s * 1.05));
            painter.rect_stroke(r, 1.0, thin, StrokeKind::Inside);
        }
        Icon::Minimize => {
            let r = s * 0.55;
            painter.line_segment([pos2(c.x - r, c.y), pos2(c.x + r, c.y)], thin);
        }
        Icon::Shield => {
            let pts = vec![
                pos2(c.x, c.y - s * 0.80),
                pos2(c.x + s * 0.42, c.y - s * 0.64),
                pos2(c.x + s * 0.68, c.y - s * 0.48),
                pos2(c.x + s * 0.62, c.y + s * 0.08),
                pos2(c.x + s * 0.40, c.y + s * 0.50),
                pos2(c.x, c.y + s * 0.80),
                pos2(c.x - s * 0.40, c.y + s * 0.50),
                pos2(c.x - s * 0.62, c.y + s * 0.08),
                pos2(c.x - s * 0.68, c.y - s * 0.48),
                pos2(c.x - s * 0.42, c.y - s * 0.64),
            ];
            painter.add(egui::Shape::closed_line(pts, thin));
            painter.line_segment(
                [pos2(c.x - s * 0.24, c.y + s * 0.04), pos2(c.x - s * 0.04, c.y + s * 0.24)],
                thin,
            );
            painter.line_segment(
                [pos2(c.x - s * 0.04, c.y + s * 0.24), pos2(c.x + s * 0.28, c.y - s * 0.16)],
                thin,
            );
        }
        Icon::MenuLines => {
            for dy in [-0.42, 0.0, 0.42] {
                painter.line_segment(
                    [
                        pos2(c.x - s * 0.55, c.y + s * dy),
                        pos2(c.x + s * 0.55, c.y + s * dy),
                    ],
                    stroke,
                );
            }
        }
        Icon::MoreDots => {
            for dx in [-0.55, 0.0, 0.55] {
                painter.circle_filled(pos2(c.x + s * dx, c.y), 1.4, color);
            }
        }
        Icon::Copy => {
            let back = Rect::from_center_size(pos2(c.x - s * 0.16, c.y - s * 0.18), vec2(s * 0.84, s * 0.98));
            let front = Rect::from_center_size(pos2(c.x + s * 0.18, c.y + s * 0.18), vec2(s * 0.84, s * 0.98));
            painter.line_segment([back.left_top(), back.right_top()], thin);
            painter.line_segment([back.left_top(), back.left_bottom()], thin);
            painter.rect_stroke(front, 1.8, thin, StrokeKind::Inside);
        }
        Icon::ThumbUp => {
            let pts = vec![
                pos2(c.x - s * 0.72, c.y - s * 0.06),
                pos2(c.x - s * 0.34, c.y - s * 0.06),
                pos2(c.x - s * 0.04, c.y - s * 0.74),
                pos2(c.x + s * 0.18, c.y - s * 0.74),
                pos2(c.x + s * 0.12, c.y - s * 0.16),
                pos2(c.x + s * 0.66, c.y - s * 0.16),
                pos2(c.x + s * 0.74, c.y + s * 0.06),
                pos2(c.x + s * 0.56, c.y + s * 0.68),
                pos2(c.x - s * 0.72, c.y + s * 0.68),
            ];
            painter.add(egui::Shape::closed_line(pts, thin));
            painter.line_segment(
                [pos2(c.x - s * 0.34, c.y - s * 0.06), pos2(c.x - s * 0.34, c.y + s * 0.68)],
                thin,
            );
        }
        Icon::ThumbDown => {
            let pts = vec![
                pos2(c.x - s * 0.72, c.y + s * 0.06),
                pos2(c.x - s * 0.34, c.y + s * 0.06),
                pos2(c.x - s * 0.04, c.y + s * 0.74),
                pos2(c.x + s * 0.18, c.y + s * 0.74),
                pos2(c.x + s * 0.12, c.y + s * 0.16),
                pos2(c.x + s * 0.66, c.y + s * 0.16),
                pos2(c.x + s * 0.74, c.y - s * 0.06),
                pos2(c.x + s * 0.56, c.y - s * 0.68),
                pos2(c.x - s * 0.72, c.y - s * 0.68),
            ];
            painter.add(egui::Shape::closed_line(pts, thin));
            painter.line_segment(
                [pos2(c.x - s * 0.34, c.y + s * 0.06), pos2(c.x - s * 0.34, c.y - s * 0.68)],
                thin,
            );
        }
        Icon::Branch => {
            // Иконка «поделиться» (<) как в оригинале
            let left = pos2(c.x - s * 0.48, c.y);
            let top_r = pos2(c.x + s * 0.46, c.y - s * 0.50);
            let bot_r = pos2(c.x + s * 0.46, c.y + s * 0.50);
            painter.line_segment([left, top_r], thin);
            painter.line_segment([left, bot_r], thin);
            let nr = s * 0.22;
            for pt in [left, top_r, bot_r] {
                painter.circle_filled(pt, nr, BG);
                painter.circle_stroke(pt, nr, thin);
            }
        }
        Icon::Github => {
            // Круглый значок с упрощённым вырезом Octocat
            painter.circle_filled(c, s * 0.78, color);
            let head = [
                pos2(c.x - s * 0.42, c.y + s * 0.08),
                pos2(c.x - s * 0.36, c.y - s * 0.26),
                pos2(c.x - s * 0.22, c.y - s * 0.42),
                pos2(c.x - s * 0.08, c.y - s * 0.24),
                pos2(c.x + s * 0.08, c.y - s * 0.24),
                pos2(c.x + s * 0.22, c.y - s * 0.42),
                pos2(c.x + s * 0.36, c.y - s * 0.26),
                pos2(c.x + s * 0.42, c.y + s * 0.08),
                pos2(c.x + s * 0.26, c.y + s * 0.30),
                pos2(c.x + s * 0.18, c.y + s * 0.34),
                pos2(c.x + s * 0.18, c.y + s * 0.78),
                pos2(c.x - s * 0.18, c.y + s * 0.78),
                pos2(c.x - s * 0.18, c.y + s * 0.34),
                pos2(c.x - s * 0.26, c.y + s * 0.30),
            ];
            painter.add(egui::Shape::convex_polygon(head[..10].to_vec(), BG, Stroke::NONE));
            painter.rect_filled(
                Rect::from_min_max(pos2(c.x - s * 0.17, c.y + s * 0.26), pos2(c.x + s * 0.17, c.y + s * 0.78)),
                0.0,
                BG,
            );
            painter.line_segment(
                [pos2(c.x - s * 0.42, c.y + s * 0.40), pos2(c.x - s * 0.17, c.y + s * 0.56)],
                Stroke::new(1.1, BG),
            );
        }
        Icon::Image => {
            let r = Rect::from_center_size(c, vec2(s * 1.44, s * 1.32));
            painter.rect_stroke(r, 2.0, thin, StrokeKind::Middle);
            painter.circle_stroke(pos2(c.x - s * 0.28, c.y - s * 0.22), s * 0.15, thin);
            painter.add(egui::Shape::line(
                vec![
                    pos2(r.left() + s * 0.10, r.bottom() - s * 0.22),
                    pos2(c.x - s * 0.12, c.y + s * 0.08),
                    pos2(c.x + s * 0.08, c.y + s * 0.28),
                    pos2(c.x + s * 0.30, c.y + s * 0.02),
                    pos2(r.right() - s * 0.10, r.bottom() - s * 0.22),
                ],
                thin,
            ));
        }
        Icon::FileDoc => {
            let r = Rect::from_center_size(c, vec2(s * 1.18, s * 1.48));
            let fold = s * 0.40;
            let page = vec![
                pos2(r.left(), r.top()),
                pos2(r.right() - fold, r.top()),
                pos2(r.right(), r.top() + fold),
                pos2(r.right(), r.bottom()),
                pos2(r.left(), r.bottom()),
            ];
            painter.add(egui::Shape::closed_line(page, thin));
            painter.add(egui::Shape::line(
                vec![
                    pos2(r.right() - fold, r.top()),
                    pos2(r.right() - fold, r.top() + fold),
                    pos2(r.right(), r.top() + fold),
                ],
                thin,
            ));
        }
    }
}

#[allow(dead_code)]
fn cubic_bezier(
    p0: (f32, f32),
    p1: (f32, f32),
    p2: (f32, f32),
    p3: (f32, f32),
    t: f32,
) -> (f32, f32) {
    let mt = 1.0 - t;
    let x = mt * mt * mt * p0.0
        + 3.0 * mt * mt * t * p1.0
        + 3.0 * mt * t * t * p2.0
        + t * t * t * p3.0;
    let y = mt * mt * mt * p0.1
        + 3.0 * mt * mt * t * p1.1
        + 3.0 * mt * t * t * p2.1
        + t * t * t * p3.1;
    (x, y)
}

fn quad_bezier(p0: (f32, f32), p1: (f32, f32), p2: (f32, f32), t: f32) -> (f32, f32) {
    let mt = 1.0 - t;
    (
        mt * mt * p0.0 + 2.0 * mt * t * p1.0 + t * t * p2.0,
        mt * mt * p0.1 + 2.0 * mt * t * p1.1 + t * t * p2.1,
    )
}

fn paint_hero_combo(painter: &egui::Painter, rect: Rect, color: Color32, cutout: Color32) {
    let w = rect.width();
    let h = rect.height();
    let pt = |u: f32, v: f32| pos2(rect.left() + u * w, rect.top() + v * h);

    // 1. Голова-маска
    let mut head_pts = Vec::with_capacity(56);
    for i in 0..56 {
        let th = (i as f32 / 56.0) * std::f32::consts::TAU;
        let (ct, st) = (th.cos(), th.sin());
        let p = if st < 0.0 { 4.0_f32 } else { 2.9_f32 };
        let ex = ct.signum() * ct.abs().powf(2.0 / p);
        let ey = st.signum() * st.abs().powf(2.0 / p);
        head_pts.push(pt(0.345 + ex * 0.312, 0.505 + ey * 0.432));
    }
    painter.add(egui::Shape::convex_polygon(head_pts, color, Stroke::NONE));

    // 2. Плавный стебель хвоста без провисания ниже брюха (0.785+0.112 = 0.897 < 0.937)
    let stem_steps = 24;
    for i in 0..=stem_steps {
        let t = i as f32 / stem_steps as f32;
        let (u, v) = quad_bezier((0.485, 0.785), (0.74, 0.815), (0.84, 0.575), t);
        let r_v = 0.112 * (1.0 - t).powf(1.5) + 0.028 * t;
        painter.circle_filled(pt(u, v), r_v * h, color);
    }

    // 3. Острые и компактные V-лопасти хвоста
    let fluke_steps = 14;
    for i in 0..=fluke_steps {
        let t = i as f32 / fluke_steps as f32;
        let bulge = (t * std::f32::consts::PI).sin() * 0.008;
        let r_l = 0.032 * (1.0 - t) + 0.013 * t + bulge;
        let (lu, lv) = quad_bezier((0.835, 0.580), (0.790, 0.495), (0.752, 0.405), t);
        painter.circle_filled(pt(lu, lv), r_l * h, color);
        let r_r = 0.032 * (1.0 - t) + 0.012 * t + bulge;
        let (ru, rv) = quad_bezier((0.848, 0.578), (0.910, 0.492), (0.955, 0.375), t);
        painter.circle_filled(pt(ru, rv), r_r * h, color);
    }

    // 4. Визор
    let mut visor_pts = Vec::with_capacity(48);
    for i in 0..48 {
        let th = (i as f32 / 48.0) * std::f32::consts::TAU;
        let (ct, st) = (th.cos(), th.sin());
        let p = if st < 0.0 { 4.6_f32 } else { 2.9_f32 };
        let ex = ct.signum() * ct.abs().powf(2.0 / p);
        let ey = st.signum() * st.abs().powf(2.0 / p);
        let taper = if ey > 0.0 { 1.0 - 0.05 * ey } else { 1.0 };
        visor_pts.push(pt(0.345 + ex * 0.258 * taper, 0.558 + ey * 0.288));
    }
    painter.add(egui::Shape::convex_polygon(visor_pts, cutout, Stroke::NONE));

    // Выемка-переносица снизу по центру
    let mut bridge_pts = Vec::with_capacity(28);
    for i in 0..28 {
        let th = (i as f32 / 28.0) * std::f32::consts::TAU;
        bridge_pts.push(pt(0.345 + th.cos() * 0.080, 0.858 + th.sin() * 0.064));
    }
    painter.add(egui::Shape::convex_polygon(bridge_pts, color, Stroke::NONE));

    // 5. Три мелкие точки на лбу
    for u in [0.155_f32, 0.222, 0.289] {
        painter.circle_filled(pt(u, 0.178), 0.026 * h, cutout);
    }

    // 6. Шестиугольник в центре визора
    let hc = pt(0.345, 0.528);
    let hex_r = 0.240 * h;
    let mut verts = [(0.0_f32, 0.0_f32); 6];
    for i in 0..6 {
        let angle = (i as f32 * 60.0).to_radians();
        verts[i] = (hc.x + angle.cos() * hex_r, hc.y + angle.sin() * hex_r);
    }
    let corner = 0.14_f32;
    let mut hex_pts = Vec::with_capacity(30);
    for i in 0..6 {
        let prev = verts[(i + 5) % 6];
        let curr = verts[i];
        let next = verts[(i + 1) % 6];
        let p0 = (
            curr.0 + (prev.0 - curr.0) * corner,
            curr.1 + (prev.1 - curr.1) * corner,
        );
        let p2 = (
            curr.0 + (next.0 - curr.0) * corner,
            curr.1 + (next.1 - curr.1) * corner,
        );
        for step in 0..=4 {
            let t = step as f32 / 4.0;
            let (x, y) = quad_bezier(p0, curr, p2, t);
            hex_pts.push(pos2(x, y));
        }
    }
    painter.add(egui::Shape::convex_polygon(hex_pts, color, Stroke::NONE));

    // 7. Две петли с чуть более широким белым S-разрезом `\` (читается даже на 40×26)
    let lobe_steps = 20;
    for sign in [1.0_f32, -1.0_f32] {
        let p0 = (0.0, -0.50 * sign);
        let p1 = (0.055 * sign, -0.055 * sign);
        let p2 = (0.50 * sign, 0.0);
        for i in 0..=lobe_steps {
            let t = i as f32 / lobe_steps as f32;
            let (lx, ly) = quad_bezier(p0, p1, p2, t);
            let u = (2.0 * t - 1.0).abs();
            let rad = hex_r * (0.068 + 0.105 * u * u);
            painter.circle_filled(pos2(hc.x + lx * hex_r, hc.y + ly * hex_r), rad, cutout);
        }
    }
}



fn draw_hero_combo(ui: &mut egui::Ui, size: egui::Vec2, color: Color32, cutout: Color32) {
    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
    paint_hero_combo(ui.painter(), rect, color, cutout);
}

fn draw_icon(ui: &mut egui::Ui, icon: Icon, size: f32, color: Color32) {
    let (rect, _) = ui.allocate_exact_size(vec2(size, size), Sense::hover());
    paint_icon(ui.painter(), rect, icon, color);
}

fn draw_model_chip(
    ui: &mut egui::Ui,
    model_name: &str,
    effort_label: &str,
    _show_badge: bool,
) -> egui::Response {
    let font = FontId::proportional(12.5);
    let model_size = ui
        .painter()
        .layout_no_wrap(model_name.to_string(), font.clone(), TEXT)
        .size();
    let effort_size = ui
        .painter()
        .layout_no_wrap(effort_label.to_string(), font.clone(), MUTED)
        .size();
    let mid_gap = 6.0;
    let chevron_w = 10.5;
    let chev_gap = 6.0;
    let pad_x = 6.0;
    let total_w = model_size.x + mid_gap + effort_size.x + chev_gap + chevron_w + pad_x * 2.0;
    let (rect, resp) = ui.allocate_exact_size(vec2(total_w, 27.0), Sense::click());
    if resp.hovered() {
        ui.painter().rect_filled(rect, 8.0, ROW_HOVER);
    }
    let mut x = rect.left() + pad_x;
    let model_color = if resp.hovered() { Color32::WHITE } else { TEXT_DIM };
    let mg = ui
        .painter()
        .layout_no_wrap(model_name.to_string(), font.clone(), model_color);
    let mw = mg.size().x;
    ui.painter()
        .galley(pos2(x, rect.center().y - mg.size().y * 0.5), mg, model_color);
    x += mw + mid_gap;
    let eg = ui
        .painter()
        .layout_no_wrap(effort_label.to_string(), font, MUTED);
    let ew = eg.size().x;
    ui.painter()
        .galley(pos2(x, rect.center().y - eg.size().y * 0.5), eg, MUTED);
    x += ew + chev_gap;
    paint_icon(
        ui.painter(),
        Rect::from_center_size(pos2(x + chevron_w * 0.5, rect.center().y + 0.5), vec2(10.5, 10.5)),
        Icon::ChevronDown,
        if resp.hovered() { TEXT } else { MUTED },
    );
    resp
}

fn draw_doc_chip(ui: &mut egui::Ui, icon: Icon, label: &str, active: bool) -> egui::Response {
    let font = FontId::new(13.0, semibold_family());
    let text_size = ui
        .painter()
        .layout_no_wrap(label.to_string(), font.clone(), TEXT)
        .size();
    let icon_size = 14.5;
    let gap = 5.0;
    let pad_x = if active { 6.0 } else { 2.0 };
    let (rect, resp) = ui.allocate_exact_size(
        vec2(icon_size + gap + text_size.x + pad_x * 2.0, 22.0),
        Sense::click(),
    );
    if active {
        ui.painter().rect(
            rect,
            6.0,
            ROW_ACTIVE,
            Stroke::new(1.0, ROW_BORDER),
            StrokeKind::Inside,
        );
    } else if resp.hovered() {
        ui.painter().rect_filled(rect, 6.0, ROW_HOVER);
    }
    let color = if active || resp.hovered() {
        Color32::WHITE
    } else {
        TEXT
    };
    let galley = ui.painter().layout_no_wrap(label.to_string(), font, color);
    paint_icon(
        ui.painter(),
        Rect::from_center_size(
            pos2(rect.left() + pad_x + icon_size * 0.5, rect.center().y),
            vec2(icon_size, icon_size),
        ),
        icon,
        color,
    );
    ui.painter().galley(
        pos2(
            rect.left() + pad_x + icon_size + gap,
            rect.center().y - galley.size().y * 0.5,
        ),
        galley,
        color,
    );
    resp
}

fn icon_button(ui: &mut egui::Ui, icon: Icon, size: f32, color: Color32) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(vec2(size + 10.0, size + 10.0), Sense::click());
    let draw_color = if response.hovered() { TEXT } else { color };
    if response.hovered() {
        ui.painter().rect_filled(rect, 6.0, ROW_HOVER);
    }
    paint_icon(
        ui.painter(),
        Rect::from_center_size(rect.center(), vec2(size, size)),
        icon,
        draw_color,
    );
    response
}

fn boxed_icon_button(ui: &mut egui::Ui, icon: Icon, size: f32, color: Color32) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(vec2(size + 12.0, size + 10.0), Sense::click());
    let fill = if response.hovered() { ROW_ACTIVE } else { CARD_ENV };
    ui.painter().rect(
        rect,
        6.0,
        fill,
        Stroke::new(1.0, COMPOSER_BORDER),
        StrokeKind::Inside,
    );
    let draw_color = if response.hovered() { TEXT } else { color };
    paint_icon(
        ui.painter(),
        Rect::from_center_size(rect.center(), vec2(size, size)),
        icon,
        draw_color,
    );
    response
}

fn window_control_button(ui: &mut egui::Ui, icon: CaptionIcon, is_close: bool) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(vec2(46.0, TOP_BAR_HEIGHT), Sense::click());
    if response.hovered() {
        let hover_bg = if is_close {
            Color32::from_rgb(196, 43, 28)
        } else {
            Color32::from_rgb(44, 44, 42)
        };
        ui.painter().rect_filled(rect, 0.0, hover_bg);
    }
    let color = if response.hovered() {
        Color32::WHITE
    } else {
        Color32::from_rgb(235, 235, 235)
    };
    paint_caption_icon(
        ui.painter(),
        rect,
        icon,
        color,
    );
    response
}

pub struct DshApp {
    paths: DshPaths,
    sessions: Vec<SessionSummary>,
    workspaces: WorkspaceRegistry,
    selected_id: Option<String>,
    active_session: Option<Session>,
    search: String,
    composer_text: String,
    status: String,
    boot_ms: u128,
    last_load_ms: u128,
    llm_config: Option<LlmConfig>,
    llm_error: Option<String>,
    selected_reasoning: Option<String>,
    reasoning_menu_open: bool,
    reasoning_menu_anchor: Option<egui::Pos2>,
    just_opened_reasoning_menu: bool,
    selected_doc_modes: HashSet<&'static str>,
    active_tab: ChatTab,
    expanded_reasoning: HashSet<String>,
    runtime: tokio::runtime::Runtime,
    client: reqwest::Client,
    chat_rx: Option<tokio::sync::mpsc::UnboundedReceiver<ChatEvent>>,
    chat_task: Option<tokio::task::JoinHandle<()>>,
    is_streaming: bool,
    stream_started_at: Option<Instant>,
    live_text: String,
    live_reasoning: String,
    last_stream_tps: Option<f32>,
    turn_start_message_index: Option<usize>,
    expanded_workspaces: HashSet<String>,
    show_all_sessions: HashSet<String>,
    show_sidebar: bool,
    search_open: bool,
}

impl DshApp {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        configure_style(&cc.egui_ctx);
        let started = Instant::now();
        let paths = DshPaths::discover();
        let sessions = load_session_summaries(&paths).unwrap_or_default();
        let workspaces = load_workspace_registry(&paths).unwrap_or_default();
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .enable_all()
            .build()
            .expect("tokio runtime");
        let client = {
            let _guard = runtime.enter();
            reqwest::Client::new()
        };
        let (llm_config, llm_error) = match discover_llm_config() {
            Ok(config) => (Some(config), None),
            Err(err) => (None, Some(format!("{err:#}"))),
        };
        let selected_reasoning = llm_config
            .as_ref()
            .and_then(|config| config.reasoning_effort.clone());
        let mut expanded_workspaces = HashSet::new();
        if let Some(default) = workspaces.default_workspace() {
            expanded_workspaces.insert(default.id.clone());
        }
        let mut app = Self {
            paths,
            sessions,
            workspaces,
            selected_id: None,
            active_session: None,
            search: String::new(),
            composer_text: String::new(),
            status: String::new(),
            boot_ms: 0,
            last_load_ms: 0,
            llm_config,
            llm_error,
            selected_reasoning,
            reasoning_menu_open: false,
            reasoning_menu_anchor: None,
            just_opened_reasoning_menu: false,
            selected_doc_modes: HashSet::new(),
            active_tab: ChatTab::Chat,
            expanded_reasoning: HashSet::new(),
            runtime,
            client,
            chat_rx: None,
            chat_task: None,
            is_streaming: false,
            stream_started_at: None,
            live_text: String::new(),
            live_reasoning: String::new(),
            last_stream_tps: None,
            turn_start_message_index: None,
            expanded_workspaces,
            show_all_sessions: HashSet::new(),
            show_sidebar: true,
            search_open: false,
        };
        if let Some(first) = app.sessions.first().cloned() {
            app.select_session(first);
        } else {
            app.status = "Сессии DSH не найдены".to_string();
        }
        app.boot_ms = started.elapsed().as_millis();
        app
    }

    #[allow(dead_code)]
    fn reload(&mut self) {
        let started = Instant::now();
        match load_session_summaries(&self.paths) {
            Ok(sessions) => {
                self.sessions = sessions;
                self.workspaces = load_workspace_registry(&self.paths).unwrap_or_default();
                if let Some(id) = self.selected_id.clone() {
                    if let Some(summary) = self.sessions.iter().find(|s| s.id == id).cloned() {
                        self.select_session(summary);
                    } else {
                        self.selected_id = None;
                        self.active_session = None;
                    }
                }
                self.status = format!("Список обновлён за {} мс", started.elapsed().as_millis());
            }
            Err(err) => {
                self.status = format!("Ошибка чтения сессий: {err:#}");
            }
        }
    }

    fn select_session(&mut self, summary: SessionSummary) {
        let started = Instant::now();
        self.selected_id = Some(summary.id.clone());
        self.active_tab = ChatTab::Chat;
        self.last_stream_tps = None;
        self.reasoning_menu_open = false;
        if let Some(workspace) = self
            .workspaces
            .workspaces
            .iter()
            .find(|workspace| workspace.path == summary.cwd)
        {
            self.expanded_workspaces.insert(workspace.id.clone());
        }
        match load_session(&summary) {
            Ok(session) => {
                self.status = format!(
                    "{} сообщений · загрузка {} мс",
                    session.messages.len(),
                    started.elapsed().as_millis()
                );
                self.active_session = Some(session);
            }
            Err(err) => {
                self.active_session = None;
                self.status = format!("Ошибка загрузки сессии: {err:#}");
            }
        }
        self.last_load_ms = started.elapsed().as_millis();
    }

    fn new_session(&mut self) {
        let workspace_path = self
            .active_session
            .as_ref()
            .map(|session| session.cwd.clone())
            .or_else(|| {
                self.workspaces
                    .default_workspace()
                    .map(|workspace| workspace.path.clone())
            });
        let Some(workspace_path) = workspace_path else {
            self.status = "Не найдено рабочее пространство для новой сессии".to_string();
            return;
        };
        let provider = self.llm_config.as_ref().map(|config| config.provider.as_str());
        let model = self.llm_config.as_ref().map(|config| config.model.as_str());
        let reasoning = self.selected_reasoning.as_deref();
        match create_session(&self.paths, &workspace_path, provider, model, reasoning) {
            Ok(summary) => {
                self.sessions.insert(0, summary.clone());
                self.select_session(summary);
                self.status = "Новая сессия создана".to_string();
            }
            Err(err) => {
                self.status = format!("Ошибка создания сессии: {err:#}");
            }
        }
    }

    fn persist_turn(&mut self) {
        let Some(start) = self.turn_start_message_index.take() else {
            return;
        };
        let Some(session) = self.active_session.as_mut() else {
            return;
        };
        if start >= session.messages.len() {
            return;
        }
        let new_messages = session.messages[start..].to_vec();
        match append_turn(session, &new_messages) {
            Ok(()) => {
                let id = session.id.clone();
                let title = session.title.clone();
                let updated_at = session.updated_at_ms;
                let steps = session.messages.len() as u64;
                session.turns = session.last_turn;
                session.steps = steps;
                if let Some(summary) = self.sessions.iter_mut().find(|summary| summary.id == id) {
                    summary.title = title;
                    summary.updated_at_ms = updated_at;
                    summary.turns = session.last_turn;
                    summary.steps = steps;
                    summary.blank = false;
                }
            }
            Err(err) => {
                self.status = format!("Ошибка сохранения сессии: {err:#}");
            }
        }
    }

    fn record_stream_stats(&mut self) {
        if let Some(started) = self.stream_started_at.take() {
            let secs = started.elapsed().as_secs_f32().max(0.25);
            let total_chars = self.live_text.chars().count() + self.live_reasoning.chars().count();
            if total_chars > 0 {
                let est_tokens = (total_chars as f32) / 3.8;
                self.last_stream_tps = Some((est_tokens / secs).max(1.0));
            }
        }
    }

    fn stop_streaming(&mut self) {
        if let Some(handle) = self.chat_task.take() {
            handle.abort();
        }
        self.chat_rx = None;
        self.record_stream_stats();
        self.finish_assistant_message(None);
        self.is_streaming = false;
        self.status = "Генерация остановлена".to_string();
        self.persist_turn();
    }

    fn poll_chat(&mut self, ctx: &egui::Context) {
        let mut events = Vec::new();
        if let Some(rx) = &mut self.chat_rx {
            while let Ok(event) = rx.try_recv() {
                events.push(event);
            }
        }
        for event in events {
            match event {
                ChatEvent::Delta { content, reasoning } => {
                    self.live_text.push_str(&content);
                    self.live_reasoning.push_str(&reasoning);
                }
                ChatEvent::ToolCalls(calls) => {
                    self.finish_assistant_message(Some(calls));
                    self.status = "Выполняю инструменты…".to_string();
                }
                ChatEvent::ToolResult { call, output } => {
                    self.push_tool_result(&call, output);
                    self.status = format!("Инструмент {} выполнен", call.name);
                }
                ChatEvent::Done => {
                    self.record_stream_stats();
                    self.finish_assistant_message(None);
                    self.is_streaming = false;
                    self.chat_rx = None;
                    self.chat_task = None;
                    self.status = "Ответ получен".to_string();
                    self.persist_turn();
                }
                ChatEvent::Error(message) => {
                    self.record_stream_stats();
                    self.finish_assistant_message(None);
                    self.is_streaming = false;
                    self.chat_rx = None;
                    self.chat_task = None;
                    self.status = format!("Ошибка LLM: {message}");
                    self.persist_turn();
                }
            }
        }
        if self.is_streaming {
            ctx.request_repaint_after(Duration::from_millis(75));
        }
    }

    fn finish_assistant_message(&mut self, tool_calls: Option<Vec<ToolCall>>) {
        let text = std::mem::take(&mut self.live_text);
        let reasoning = std::mem::take(&mut self.live_reasoning);
        let mut blocks = Vec::new();
        if !reasoning.is_empty() {
            blocks.push(MessageBlock::Reasoning(reasoning));
        }
        if !text.is_empty() {
            blocks.push(MessageBlock::Text(text));
        }
        if let Some(calls) = tool_calls {
            for call in calls {
                blocks.push(MessageBlock::ToolCall {
                    id: call.id,
                    name: call.name,
                    arguments: call.arguments,
                });
            }
        }
        if blocks.is_empty() {
            return;
        }
        if let Some(session) = self.active_session.as_mut() {
            session.messages.push(ChatMessage {
                id: format!("local-assistant-{}", now_ms()),
                role: Role::Assistant,
                time_ms: now_ms(),
                turn: None,
                step: None,
                usage_tokens: None,
                blocks,
            });
        }
    }

    fn push_tool_result(&mut self, call: &ToolCall, output: String) {
        if let Some(session) = self.active_session.as_mut() {
            session.messages.push(ChatMessage {
                id: format!("local-tool-{}", now_ms()),
                role: Role::Tool,
                time_ms: now_ms(),
                turn: None,
                step: None,
                usage_tokens: None,
                blocks: vec![MessageBlock::ToolResult {
                    call_id: call.id.clone(),
                    name: Some(call.name.clone()),
                    text: output,
                }],
            });
        }
    }

    fn send_message(&mut self) {
        let Some(mut config) = self.llm_config.clone() else {
            self.status = self
                .llm_error
                .clone()
                .unwrap_or_else(|| "LLM-конфиг не найден".to_string());
            return;
        };
        let text = self.composer_text.trim().to_string();
        if text.is_empty() || self.is_streaming {
            return;
        }
        config.reasoning_effort = self.selected_reasoning.clone();
        self.reasoning_menu_open = false;

        let (cwd, mut messages, session_id, derived_preview_title) = {
            let Some(session) = self.active_session.as_mut() else {
                self.status = "Сначала выберите сессию".to_string();
                return;
            };
            let messages = build_api_messages(session, &text);
            let cwd = session.cwd.clone();
            self.turn_start_message_index = Some(session.messages.len());
            let user_time = now_ms();
            let needs_title = session.title == "Новая сессия" || session.title.trim().is_empty();
            let preview_title = if needs_title {
                Some(derive_preview_title(&text))
            } else {
                None
            };
            session.messages.push(ChatMessage {
                id: format!("local-user-{user_time}"),
                role: Role::User,
                time_ms: user_time,
                turn: None,
                step: None,
                usage_tokens: None,
                blocks: vec![MessageBlock::Text(text)],
            });
            (cwd, messages, session.id.clone(), preview_title)
        };

        if let Some(preview_title) = derived_preview_title {
            if let Some(summary) = self.sessions.iter_mut().find(|s| s.id == session_id) {
                summary.title = preview_title;
                summary.blank = false;
                summary.updated_at_ms = now_ms();
            }
        }

        self.composer_text.clear();
        self.live_text.clear();
        self.live_reasoning.clear();
        self.last_stream_tps = None;
        self.is_streaming = true;
        self.stream_started_at = Some(Instant::now());
        self.status = format!("Запрос к {}/{}…", config.provider, config.model);
        let (tx, rx) = tokio::sync::mpsc::unbounded_channel();
        self.chat_rx = Some(rx);
        let client = self.client.clone();
        self.chat_task = Some(self.runtime.spawn(async move {
            let _ = run_turn(&client, &config, &mut messages, &cwd, tx).await;
        }));
    }

    fn current_header_title(&self) -> String {
        if let Some(id) = self.selected_id.as_deref() {
            if let Some(summary) = self.sessions.iter().find(|s| s.id == id) {
                if !summary.title.trim().is_empty() {
                    return summary.title.clone();
                }
            }
        }
        self.active_session
            .as_ref()
            .map(|s| s.title.clone())
            .unwrap_or_else(|| "Новая сессия".to_string())
    }

    fn menu_bar(&mut self, ui: &mut egui::Ui) {
        let rect = ui.max_rect();
        let drag_rect = Rect::from_min_max(
            rect.min,
            pos2((rect.max.x - 130.0).max(rect.min.x), rect.max.y),
        );
        let drag = ui.interact(
            drag_rect,
            egui::Id::unique("title_bar_drag"),
            Sense::click_and_drag(),
        );
        if drag.drag_started_by(egui::PointerButton::Primary) {
            ui.send_viewport_cmd(ViewportCommand::StartDrag);
        }
        if drag.double_clicked() {
            let maximized = ui.input(|i| i.viewport().maximized.unwrap_or(false));
            ui.send_viewport_cmd(ViewportCommand::Maximized(!maximized));
        }
        ui.horizontal(|ui| {
            ui.add_space(6.0);
            if icon_button(ui, Icon::SidebarLeft, 15.5, TEXT_DIM).clicked() {
                self.show_sidebar = !self.show_sidebar;
            }
            ui.add_space(8.0);
            ui.add(
                egui::Button::new(RichText::new("Приложение").size(13.5).color(TEXT_DIM))
                    .frame(false),
            );
            ui.add_space(2.0);
            ui.add(
                egui::Button::new(RichText::new("Правка").size(13.5).color(TEXT_DIM))
                    .frame(false),
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 0.0;
                if window_control_button(ui, CaptionIcon::Close, true).clicked() {
                    ui.send_viewport_cmd(ViewportCommand::Close);
                }
                let maximized = ui.input(|i| i.viewport().maximized.unwrap_or(false));
                let restore_icon = if maximized {
                    CaptionIcon::Restore
                } else {
                    CaptionIcon::Maximize
                };
                if window_control_button(ui, restore_icon, false).clicked() {
                    ui.send_viewport_cmd(ViewportCommand::Maximized(!maximized));
                }
                if window_control_button(ui, CaptionIcon::Minimize, false).clicked() {
                    ui.send_viewport_cmd(ViewportCommand::Minimized(true));
                }
            });
        });
    }

    fn sidebar(&mut self, ui: &mut egui::Ui) {
        let panel_rect = ui.max_rect();
        if new_session_button(ui) {
            self.new_session();
        }
        ui.add_space(10.0);
        nav_item(ui, Icon::Grid, "Workbenches", Some("Sessions"));
        nav_item(ui, Icon::Puzzle, "Плагины", None);
        nav_item(ui, Icon::Clock, "Задачи автоматизации", None);
        nav_item(ui, Icon::MoreGrid, "Ещё", None);
        ui.add_space(12.0);
        ui.horizontal(|ui| {
            ui.add_space(6.0);
            ui.label(RichText::new("Рабочие пространства").size(12.5).color(MUTED));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 0.0;
                let _ = icon_button(ui, Icon::FolderPlus, 14.0, MUTED);
                let _ = icon_button(ui, Icon::Sliders, 13.5, MUTED);
                let search_color = if self.search_open { ACCENT } else { MUTED };
                if icon_button(ui, Icon::Search, 13.5, search_color).clicked() {
                    self.search_open = !self.search_open;
                }
            });
        });
        ui.add_space(4.0);
        if self.search_open {
            ui.add(
                egui::TextEdit::singleline(&mut self.search)
                    .hint_text("Поиск по названию или пути…")
                    .font(FontId::proportional(13.0))
                    .desired_width(f32::INFINITY),
            );
            ui.add_space(4.0);
        }
        let query = if self.search_open {
            self.search.trim().to_lowercase()
        } else {
            String::new()
        };
        let mut chosen: Option<SessionSummary> = None;
        let scroll_height = (ui.available_height() - 48.0).max(120.0);
        let active_cwd = self.active_session.as_ref().map(|s| s.cwd.clone());
        egui::ScrollArea::vertical()
            .max_height(scroll_height)
            .auto_shrink(false)
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 2.0;
                let workspaces = self.workspaces.workspaces.clone();
                let mut shown_count = 0usize;
                for workspace in &workspaces {
                    let mut items: Vec<&SessionSummary> = self
                        .sessions
                        .iter()
                        .filter(|summary| {
                            summary.cwd == workspace.path && session_matches(summary, &query)
                        })
                        .collect();
                    if items.is_empty() {
                        continue;
                    }
                    items.sort_by(|a, b| b.updated_at_ms.cmp(&a.updated_at_ms));
                    let expanded = self.expanded_workspaces.contains(&workspace.id);
                    let is_default = self.workspaces.default_workspace_id.as_deref()
                        == Some(workspace.id.as_str());
                    let is_active = active_cwd.as_deref() == Some(workspace.path.as_path());
                    let title = workspace_display_title(&self.workspaces, workspace);
                    if workspace_header(ui, &title, is_default || is_active) {
                        if expanded {
                            self.expanded_workspaces.remove(&workspace.id);
                        } else {
                            self.expanded_workspaces.insert(workspace.id.clone());
                        }
                    }
                    if !expanded {
                        continue;
                    }
                    let show_all = self.show_all_sessions.contains(&workspace.id);
                    let limit = if show_all { items.len() } else { items.len().min(5) };
                    for summary in items.iter().take(limit) {
                        shown_count += 1;
                        let selected = self.selected_id.as_deref() == Some(summary.id.as_str());
                        if session_row(ui, summary, selected) {
                            chosen = Some((*summary).clone());
                        }
                    }
                    if items.len() > limit {
                        let (more_rect, more_resp) = ui.allocate_exact_size(
                            vec2(ui.available_width(), 24.0),
                            Sense::click(),
                        );
                        let more_color = if more_resp.hovered() { TEXT } else { MUTED };
                        let galley = ui.painter().layout_no_wrap(
                            format!("Показать больше сеансов {}", items.len() - limit),
                            FontId::proportional(12.0),
                            more_color,
                        );
                        ui.painter().galley(
                            pos2(
                                more_rect.left() + 18.0,
                                more_rect.center().y - galley.size().y / 2.0,
                            ),
                            galley,
                            more_color,
                        );
                        if more_resp.clicked() {
                            self.show_all_sessions.insert(workspace.id.clone());
                        }
                    }
                }
                if shown_count == 0 {
                    ui.label(
                        RichText::new(if self.sessions.is_empty() {
                            "Сессий пока нет"
                        } else {
                            "Ничего не найдено"
                        })
                        .size(13.0)
                        .color(MUTED),
                    );
                }
            });
        if let Some(summary) = chosen {
            self.select_session(summary);
        }
        ui.with_layout(egui::Layout::bottom_up(egui::Align::Min), |ui| {
            ui.add_space(4.0);
            ui.allocate_ui_with_layout(
                vec2(ui.available_width(), 28.0),
                egui::Layout::left_to_right(egui::Align::Center),
                |ui| {
                    ui.add_space(4.0);
                    draw_icon(ui, Icon::Settings, 16.0, TEXT);
                    ui.add_space(2.0);
                    ui.label(RichText::new("Настройки").size(13.5).color(TEXT));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.spacing_mut().item_spacing.x = 2.0;
                        let _ = icon_button(ui, Icon::Smartphone, 16.0, TEXT_DIM);
                        let _ = icon_button(ui, Icon::Wrench, 16.0, TEXT_DIM);
                    });
                },
            );
        });

        ui.painter().line_segment(
            [
                pos2(panel_rect.right() + 10.0, panel_rect.top() - 8.0),
                pos2(panel_rect.right() + 10.0, panel_rect.bottom() + 8.0),
            ],
            Stroke::new(1.0, BORDER),
        );
    }

    fn conversation(&mut self, ui: &mut egui::Ui) {
        let has_messages = self
            .active_session
            .as_ref()
            .map(|session| !session.messages.is_empty())
            .unwrap_or(false);
        if !has_messages {
            let rect = ui.max_rect();
            let split_rect = Rect::from_min_size(
                pos2(rect.max.x - 30.0, rect.min.y + 2.0),
                vec2(26.0, 26.0),
            );
            let split_resp = ui
                .interact(
                    split_rect,
                    egui::Id::unique("top_right_panel_toggle"),
                    Sense::click(),
                )
                .on_hover_text("Показать / скрыть боковую панель");
            if split_resp.hovered() {
                ui.painter().rect_filled(split_rect, 6.0, ROW_HOVER);
            }
            paint_icon(
                ui.painter(),
                Rect::from_center_size(split_rect.center(), vec2(16.0, 16.0)),
            Icon::SidebarRight,
                if split_resp.hovered() { TEXT } else { MUTED },
            );
            if split_resp.clicked() {
                self.show_sidebar = !self.show_sidebar;
            }
            self.empty_state(ui);
        } else {
            self.messages_view(ui);
        }
    }

fn empty_state(&mut self, ui: &mut egui::Ui) {
        let top = ((ui.available_height() - 210.0) * 0.54).max(32.0);
        ui.add_space(top);

        let title_font = FontId::new(24.0, semibold_family());
        let title_galley = ui.painter().layout_no_wrap(
            "В неизвестность".to_string(),
            title_font.clone(),
            TEXT,
        );
        let badge_galley = ui.painter().layout_no_wrap(
            "Предварительный просмотр".to_string(),
            FontId::proportional(11.0),
            BADGE_TEXT,
        );
        let hero_size = vec2(40.0, 26.0);
        let gap_1 = 9.0;
        let gap_2 = 10.0;
        let badge_w = badge_galley.size().x + 18.0;
        let hero_total_w = hero_size.x + gap_1 + title_galley.size().x + gap_2 + badge_w;
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            ui.add_space(((ui.available_width() - hero_total_w) * 0.5).max(0.0));
            ui.allocate_ui_with_layout(
                vec2(hero_total_w, 30.0),
                egui::Layout::left_to_right(egui::Align::Center),
                |ui| {
                    ui.spacing_mut().item_spacing.x = 0.0;
                    draw_hero_combo(ui, hero_size, Color32::WHITE, BG);
                    ui.add_space(gap_1);
                    ui.label(RichText::new("В неизвестность").font(title_font).color(TEXT));
                    ui.add_space(gap_2);
                    preview_badge(ui);
                },
            );
        });

        ui.add_space(22.0);
        let content_width = ui.available_width().min(COMPOSER_WIDTH);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            ui.add_space(((ui.available_width() - content_width) * 0.5).max(0.0));
            ui.allocate_ui_with_layout(
                vec2(content_width, 0.0),
                egui::Layout::top_down(egui::Align::Min),
                |ui| {
                    self.settings_row(ui, content_width);
                    ui.add_space(8.0);
                    self.composer(ui, content_width, false);
                },
            );
        });
    }

    fn messages_view(&mut self, ui: &mut egui::Ui) {
        let header_title = self.current_header_title();
        let Some(_) = &self.active_session else {
            return;
        };

        // Шапка чата
        ui.horizontal(|ui| {
            let short_title = truncate_to_width(
                ui.painter(),
                &header_title,
                FontId::new(15.0, semibold_family()),
                320.0,
            );
            ui.label(
                RichText::new(short_title)
                    .font(FontId::new(15.0, semibold_family()))
                    .color(TEXT),
            );
            ui.add_space(12.0);
            draw_icon(ui, Icon::Sliders, 13.0, MUTED);
            ui.add_space(2.0);
            ui.label(RichText::new("Стандартный режим").size(13.0).color(MUTED));

            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                if icon_button(ui, Icon::SidebarRight, 15.5, MUTED).clicked() {
                    self.show_sidebar = !self.show_sidebar;
                }
                let _ = icon_button(ui, Icon::MoreDots, 15.0, MUTED);
                let _ = boxed_icon_button(ui, Icon::MenuLines, 14.0, TEXT_DIM);
            });
        });

        ui.add_space(8.0);
        // Вкладки: Чат / Траектория / ...
        let mut active_tab_span: Option<(f32, f32)> = None;
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 20.0;
            let chat_active = self.active_tab == ChatTab::Chat;
            let chat_resp = ui.add(
                egui::Label::new(
                    RichText::new("Чат")
                        .font(if chat_active {
                            FontId::new(13.5, semibold_family())
                        } else {
                            FontId::proportional(13.5)
                        })
                        .color(if chat_active { ACCENT } else { MUTED }),
                )
                .sense(Sense::click()),
            );
            if chat_resp.clicked() {
                self.active_tab = ChatTab::Chat;
            }
            if chat_active {
                active_tab_span = Some((chat_resp.rect.left(), chat_resp.rect.right()));
            }

            let traj_active = self.active_tab == ChatTab::Trajectory;
            let traj_resp = ui.add(
                egui::Label::new(
                    RichText::new("Траектория")
                        .font(if traj_active {
                            FontId::new(13.5, semibold_family())
                        } else {
                            FontId::proportional(13.5)
                        })
                        .color(if traj_active { ACCENT } else { MUTED }),
                )
                .sense(Sense::click()),
            );
            if traj_resp.clicked() {
                self.active_tab = ChatTab::Trajectory;
            }
            if traj_active {
                active_tab_span = Some((traj_resp.rect.left(), traj_resp.rect.right()));
            }

            ui.label(RichText::new("...").size(13.5).color(MUTED));
        });

        ui.add_space(6.0);
        let sep_y = ui.cursor().min.y;
        ui.painter().line_segment(
            [pos2(ui.max_rect().left() - 16.0, sep_y), pos2(ui.max_rect().right() + 16.0, sep_y)],
            Stroke::new(1.0, BORDER),
        );
        if let Some((left, right)) = active_tab_span {
            ui.painter().line_segment(
                [pos2(left, sep_y - 1.0), pos2(right, sep_y - 1.0)],
                Stroke::new(2.5, ACCENT),
            );
        }
        ui.add_space(10.0);

        let content_rect = Rect::from_min_max(
            pos2(ui.max_rect().left(), sep_y + 2.0),
            ui.max_rect().max,
        );
        let col_width = ui.available_width().min(MESSAGE_COL_WIDTH);

        let (env_short_name, env_path, tick_count) = if let Some(session) = &self.active_session {
            let short = session
                .cwd
                .file_name()
                .and_then(|n| n.to_str())
                .filter(|s| !s.is_empty())
                .map(ToOwned::to_owned)
                .unwrap_or_else(|| {
                    self.workspaces
                        .workspaces
                        .iter()
                        .find(|w| w.path == session.cwd)
                        .map(|w| w.title.clone())
                        .unwrap_or_else(|| "workspace".to_string())
                });
            let path = session.cwd.to_string_lossy().into_owned();
            let ticks = session
                .messages
                .iter()
                .filter(|m| matches!(m.role, Role::User | Role::Assistant))
                .count();
            (Some(short), Some(path), ticks)
        } else {
            (None, None, 0)
        };

        let mut expanded_reasoning = std::mem::take(&mut self.expanded_reasoning);
        let active_tab = self.active_tab;
        let is_streaming = self.is_streaming;
        let live_text = self.live_text.clone();
        let live_reasoning = self.live_reasoning.clone();
        let elapsed_secs = self
            .stream_started_at
            .map(|s| s.elapsed().as_secs())
            .unwrap_or(0);

        egui::ScrollArea::vertical()
            .auto_shrink(false)
            .stick_to_bottom(active_tab == ChatTab::Chat)
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 0.0;
                    ui.add_space(((ui.available_width() - col_width) * 0.5).max(0.0));
                    ui.allocate_ui_with_layout(
                        vec2(col_width, 0.0),
                        egui::Layout::top_down(egui::Align::Min),
                        |ui| {
                            ui.set_width(col_width);
                            if let Some(session) = &self.active_session {
                                match active_tab {
                                    ChatTab::Chat => {
                                        for message in &session.messages {
                                            render_message_clean(
                                                ui,
                                                message,
                                                col_width,
                                                &mut expanded_reasoning,
                                            );
                                            ui.add_space(16.0);
                                        }
                                        if is_streaming
                                            || !live_text.is_empty()
                                            || !live_reasoning.is_empty()
                                        {
                                            render_analysis_header(ui);
                                            if !live_reasoning.is_empty() {
                                                render_reasoning_block(
                                                    ui,
                                                    "live-reasoning",
                                                    &format!(
                                                        "Глубокое размышление в течение {} с",
                                                        elapsed_secs.max(1)
                                                    ),
                                                    &live_reasoning,
                                                    &mut expanded_reasoning,
                                                    is_streaming,
                                                );
                                                ui.add_space(8.0);
                                            } else if live_text.is_empty() && is_streaming {
                                                render_thinking_indicator(ui, elapsed_secs);
                                                ui.add_space(8.0);
                                            }
                                            if !live_text.is_empty() {
                                                render_markdown(ui, &truncate(&live_text, 12_000));
                                                ui.add_space(14.0);
                                            }
                                        }
                                    }
                                    ChatTab::Trajectory => {
                                        render_trajectory_view(ui, session);
                                    }
                                }
                            }
                            ui.add_space(18.0);
                        },
                    );
                });
            });
        self.expanded_reasoning = expanded_reasoning;

        let side_space = (content_rect.width() - col_width) * 0.5;
        if active_tab == ChatTab::Chat && side_space >= 44.0 && tick_count > 1 {
            let shown_ticks = tick_count.min(20);
            let step_y = 8.0;
            let total_h = (shown_ticks as f32 - 1.0) * step_y;
            let start_y = content_rect.center().y - total_h * 0.5;
            let x = content_rect.left() + 10.0;
            for i in 0..shown_ticks {
                let is_last = i + 1 == shown_ticks;
                let y = start_y + i as f32 * step_y;
                let tick_w = if is_last { 22.0 } else { 10.0 };
                let tick_color = if is_last {
                    TEXT
                } else {
                    Color32::from_rgb(76, 80, 88)
                };
                ui.painter().line_segment(
                    [pos2(x, y), pos2(x + tick_w, y)],
                    Stroke::new(if is_last { 2.0 } else { 1.3 }, tick_color),
                );
            }
        }

        if active_tab == ChatTab::Chat && side_space >= 276.0 {
            if let (Some(short_name), Some(path)) = (env_short_name, env_path) {
                let card_w = (side_space - 20.0).clamp(236.0, 268.0);
                let card_h = 62.0;
                let card_rect = Rect::from_min_size(
                    pos2(content_rect.right() - card_w - 6.0, content_rect.top() + 16.0),
                    vec2(card_w, card_h),
                );
                ui.painter().rect(
                    card_rect,
                    10.0,
                    CARD_ENV,
                    Stroke::new(1.0, BORDER),
                    StrokeKind::Inside,
                );
                let header_g = ui.painter().layout_no_wrap(
                    "Среда".to_string(),
                    FontId::proportional(12.0),
                    MUTED,
                );
                ui.painter().galley(
                    pos2(card_rect.left() + 12.0, card_rect.top() + 10.0),
                    header_g,
                    MUTED,
                );
                let icon_rect = Rect::from_center_size(
                    pos2(card_rect.left() + 19.0, card_rect.top() + 40.0),
                    vec2(14.0, 14.0),
                );
                paint_icon(ui.painter(), icon_rect, Icon::Folder, TEXT_DIM);
                let env_label = format!("{short_name} - {path}");
                let trimmed = truncate_to_width(
                    ui.painter(),
                    &env_label,
                    FontId::proportional(12.5),
                    card_w - 42.0,
                );
                let row_g = ui.painter().layout_no_wrap(
                    trimmed,
                    FontId::proportional(12.5),
                    TEXT_DIM,
                );
                ui.painter().galley(
                    pos2(card_rect.left() + 31.0, card_rect.top() + 40.0 - row_g.size().y * 0.5),
                    row_g,
                    TEXT_DIM,
                );
            }
        }
    }

    fn settings_row(&mut self, ui: &mut egui::Ui, width: f32) {
        let workspace_title = self
            .active_session
            .as_ref()
            .and_then(|session| {
                self.workspaces
                    .workspaces
                    .iter()
                    .find(|workspace| workspace.path == session.cwd)
                    .map(|workspace| workspace_display_title(&self.workspaces, workspace))
            })
            .or_else(|| {
                self.workspaces
                    .default_workspace()
                    .map(|workspace| workspace_display_title(&self.workspaces, workspace))
            })
            .unwrap_or_else(|| "Рабочая область по умолчанию".to_string());

        let mut toggled_doc: Option<&'static str> = None;
        ui.allocate_ui_with_layout(
            vec2(width, 24.0),
            egui::Layout::left_to_right(egui::Align::Center),
            |ui| {
                ui.spacing_mut().item_spacing.x = 5.0;
                draw_icon(ui, Icon::FolderOpen, 14.5, TEXT_DIM);
                let shown_ws = truncate_to_width(
                    ui.painter(),
                    &workspace_title,
                    FontId::proportional(13.0),
                    240.0,
                );
                ui.label(RichText::new(shown_ws).size(13.0).color(TEXT_DIM));
                draw_icon(ui, Icon::ChevronDown, 11.0, MUTED);

                ui.add_space(12.0);
                draw_icon(ui, Icon::ModeAgent, 14.5, TEXT_DIM);
                ui.label(RichText::new("Стандартный режим").size(13.0).color(TEXT_DIM));
                draw_icon(ui, Icon::ChevronDown, 11.0, MUTED);

                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = 12.0;
                    for (icon, label) in [
                        (Icon::DocExcel, "Excel"),
                        (Icon::DocWord, "Word"),
                        (Icon::DocPpt, "PPT"),
                    ] {
                        let active = self.selected_doc_modes.contains(label);
                        if draw_doc_chip(ui, icon, label, active).clicked() {
                            toggled_doc = Some(label);
                        }
                    }
                });
            },
        );
        if let Some(doc) = toggled_doc {
            if !self.selected_doc_modes.remove(doc) {
                self.selected_doc_modes.insert(doc);
            }
        }
    }

    fn composer(&mut self, ui: &mut egui::Ui, width: f32, in_chat: bool) {
        let hint = if in_chat {
            "Отправьте сообщение или запустите задачу, /команды, @файлы или сеансы"
        } else {
            "Опишите, что вы хотите построить: /команды, @файлы или сеансы."
        };
        let access_label = if in_chat {
            "Полный доступ"
        } else {
            "Запись в рабочей области"
        };

        let composer_id = egui::Id::unique("composer_text_edit");
        let focused = ui.ctx().memory(|m| m.has_focus(composer_id));
        let submit_enter = focused
            && ui.input_mut(|i| {
                if i.key_pressed(egui::Key::Enter)
                    && !i.modifiers.shift
                    && !i.modifiers.ctrl
                    && !i.modifiers.alt
                    && !i.modifiers.command
                {
                    i.consume_key(egui::Modifiers::NONE, egui::Key::Enter)
                } else {
                    false
                }
            });

        let mut should_send = submit_enter && !self.composer_text.trim().is_empty() && !self.is_streaming;
        let mut should_stop = false;
        let mut clicked_model_anchor: Option<egui::Pos2> = None;

        ui.allocate_ui_with_layout(
            vec2(width, 0.0),
            egui::Layout::top_down(egui::Align::Min),
            |ui| {
                egui::Frame::new()
                    .fill(COMPOSER)
                    .stroke(Stroke::new(1.0, Color32::from_rgb(50, 50, 48)))
                    .corner_radius(18.0)
                    .inner_margin(egui::Margin::symmetric(14, 11))
                    .show(ui, |ui| {
                        ui.spacing_mut().item_spacing.y = 0.0;
                        ui.set_width(ui.available_width());
                        ui.add(
                            egui::TextEdit::multiline(&mut self.composer_text)
                                .id(composer_id)
                                .frame(egui::Frame::NONE)
                                .hint_text(RichText::new(hint).color(Color32::from_rgb(122, 122, 118)))
                                .font(FontId::proportional(BODY_SIZE))
                                .desired_rows(1)
                                .desired_width(f32::INFINITY),
                        );
                        ui.add_space(16.0);
                        ui.horizontal(|ui| {
                            let (plus_rect, plus_resp) =
                                ui.allocate_exact_size(vec2(28.0, 28.0), Sense::click());
                            ui.painter().rect_filled(
                                plus_rect,
                                14.0,
                                if plus_resp.hovered() {
                                    Color32::from_rgb(66, 66, 64)
                                } else {
                                    Color32::from_rgb(52, 52, 50)
                                },
                            );
                            paint_icon(
                                ui.painter(),
                                Rect::from_center_size(plus_rect.center(), vec2(13.5, 13.5)),
                                Icon::Plus,
                                TEXT,
                            );
                            ui.add_space(8.0);
                            draw_icon(ui, Icon::Shield, 14.0, TEXT);
                            ui.add_space(2.0);
                            ui.label(
                                RichText::new(access_label)
                                    .font(FontId::new(13.0, semibold_family()))
                                    .color(TEXT),
                            );
                            draw_icon(ui, Icon::ChevronDown, 11.0, MUTED);

                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                let (action_rect, action_resp) =
                                    ui.allocate_exact_size(vec2(32.0, 32.0), Sense::click());
                                if self.is_streaming {
                                    let stop_fill = if action_resp.hovered() {
                                        Color32::from_rgb(94, 98, 110)
                                    } else {
                                        Color32::from_rgb(72, 76, 86)
                                    };
                                    ui.painter().rect_filled(action_rect, 16.0, stop_fill);
                                    paint_icon(
                                        ui.painter(),
                                        Rect::from_center_size(
                                            action_rect.center(),
                                            vec2(14.0, 14.0),
                                        ),
                                        Icon::Stop,
                                        TEXT,
                                    );
                                    if action_resp
                                        .on_hover_text("Остановить генерацию")
                                        .clicked()
                                    {
                                        should_stop = true;
                                    }
                                } else {
                                    let can_send = !self.composer_text.trim().is_empty();
                                    let send_fill = if can_send {
                                        if action_resp.hovered() {
                                            Color32::from_rgb(116, 170, 250)
                                        } else {
                                            ACCENT
                                        }
                                    } else {
                                        Color32::from_rgb(68, 86, 118)
                                    };
                                    ui.painter().rect_filled(action_rect, 16.0, send_fill);
                                    paint_icon(
                                        ui.painter(),
                                        Rect::from_center_size(
                                            action_rect.center(),
                                            vec2(14.5, 14.5),
                                        ),
                                        Icon::ArrowUp,
                                        if can_send {
                                            Color32::WHITE
                                        } else {
                                            Color32::from_rgb(192, 200, 214)
                                        },
                                    );
                                    if can_send && action_resp.clicked() {
                                        should_send = true;
                                    }
                                }
                                ui.add_space(4.0);
                                let (model_name, effort_label) = self
                                    .llm_config
                                    .as_ref()
                                    .map(|c| {
                                        (
                                            model_base_name(c),
                                            reasoning_display_label(
                                                self.selected_reasoning.as_deref(),
                                            ),
                                        )
                                    })
                                    .unwrap_or_else(|| {
                                        ("Модель не найдена".to_string(), String::new())
                                    });
                                let model_resp = draw_model_chip(
                                    ui,
                                    &model_name,
                                    &effort_label,
                                    in_chat && self.llm_config.is_some(),
                                );
                                if self.llm_config.is_some() && model_resp.clicked() {
                                    clicked_model_anchor = Some(model_resp.rect.right_top());
                                }
                            });
                        });
                    });
            },
        );

        if let Some(anchor) = clicked_model_anchor {
            if self.reasoning_menu_open {
                self.reasoning_menu_open = false;
            } else {
                self.reasoning_menu_open = true;
                self.reasoning_menu_anchor = Some(anchor);
                self.just_opened_reasoning_menu = true;
            }
        }
        if should_stop {
            self.stop_streaming();
        } else if should_send {
            self.send_message();
        }
    }

    fn render_reasoning_popup(&mut self, ctx: &egui::Context) {
        if !self.reasoning_menu_open {
            self.just_opened_reasoning_menu = false;
            return;
        }
        let mut close = false;
        let mut picked: Option<Option<String>> = None;
        let anchor = self.reasoning_menu_anchor.unwrap_or(pos2(800.0, 480.0));
        let menu_w = 192.0;
        let menu_h = 180.0;
        let menu_pos = pos2(
            (anchor.x - menu_w).max(16.0),
            (anchor.y - menu_h - 8.0).max(44.0),
        );
        let area_resp = egui::Area::new(egui::Id::unique("reasoning_menu_popup"))
            .order(egui::Order::Foreground)
            .fixed_pos(menu_pos)
            .show(ctx, |ui| {
                egui::Frame::new()
                    .fill(Color32::from_rgb(36, 37, 42))
                    .stroke(Stroke::new(1.0, Color32::from_rgb(58, 60, 68)))
                    .corner_radius(10.0)
                    .inner_margin(egui::Margin::symmetric(6, 6))
                    .show(ui, |ui| {
                        ui.set_width(menu_w - 12.0);
                        ui.add_space(2.0);
                        ui.horizontal(|ui| {
                            ui.add_space(8.0);
                            ui.label(
                                RichText::new("Режим")
                                    .size(11.5)
                                    .color(MUTED),
                            );
                        });
                        ui.add_space(4.0);
                        let options: [(Option<&str>, &str); 5] = [
                            (None, "по умолчанию"),
                            (Some("low"), "Low"),
                            (Some("medium"), "Medium"),
                            (Some("high"), "High"),
                            (Some("max"), "Max"),
                        ];
                        for (val, label) in options {
                            let active = self.selected_reasoning.as_deref() == val;
                            let (r, resp) = ui.allocate_exact_size(
                                vec2(ui.available_width(), 27.0),
                                Sense::click(),
                            );
                            if active {
                                ui.painter().rect_filled(r, 6.0, ROW_ACTIVE);
                            } else if resp.hovered() {
                                ui.painter().rect_filled(r, 6.0, ROW_HOVER);
                            }
                            let text_color = if active || resp.hovered() { TEXT } else { TEXT_DIM };
                            let g = ui.painter().layout_no_wrap(
                                label.to_string(),
                                FontId::proportional(13.0),
                                text_color,
                            );
                            ui.painter().galley(
                                pos2(r.left() + 8.0, r.center().y - g.size().y * 0.5),
                                g,
                                text_color,
                            );
                            if active {
                                ui.painter().circle_filled(
                                    pos2(r.right() - 10.0, r.center().y),
                                    2.5,
                                    ACCENT,
                                );
                            }
                            if resp.clicked() {
                                picked = Some(val.map(ToOwned::to_owned));
                                close = true;
                            }
                        }
                    });
            });
        if let Some(val) = picked {
            self.selected_reasoning = val;
        }
        let clicked_outside = ctx.input(|i| {
            i.pointer.any_click()
                && i.pointer
                    .interact_pos()
                    .map(|p| !area_resp.response.rect.contains(p))
                    .unwrap_or(false)
        });
        if ctx.input(|i| i.key_pressed(egui::Key::Escape))
            || (clicked_outside && !self.just_opened_reasoning_menu)
        {
            close = true;
        }
        self.just_opened_reasoning_menu = false;
        if close {
            self.reasoning_menu_open = false;
        }
    }

    fn chat_doc_chips_row(&mut self, ui: &mut egui::Ui, width: f32) {
        let mut toggled_doc: Option<&'static str> = None;
        ui.allocate_ui_with_layout(
            vec2(width, 22.0),
            egui::Layout::right_to_left(egui::Align::Center),
            |ui| {
                ui.spacing_mut().item_spacing.x = 12.0;
                for (icon, label) in [(Icon::DocExcel, "Excel"), (Icon::DocWord, "Word")] {
                    let active = self.selected_doc_modes.contains(label);
                    if draw_doc_chip(ui, icon, label, active).clicked() {
                        toggled_doc = Some(label);
                    }
                }
            },
        );
        if let Some(doc) = toggled_doc {
            if !self.selected_doc_modes.remove(doc) {
                self.selected_doc_modes.insert(doc);
            }
        }
    }

    fn telemetry_bar(&self, ui: &mut egui::Ui, width: f32) {
        let Some(session) = &self.active_session else {
            return;
        };
        let turns = session.turns.max(session.last_turn);
        let steps = session.steps.max(session.messages.len() as u64);
        let mut head = format!("Ходов: {turns}, шагов: {steps}");
        if let Some(tps) = self.last_stream_tps {
            head.push_str(&format!(" · {tps:.0} tok/s"));
        }
        let mut parts: Vec<(String, bool)> = vec![(head, false)];
        if let Some(tok) = session.total_tokens {
            parts.push((format!("{} ток", format_compact_tokens(tok)), true));
        }
        if let Some(pct) = session.cache_hit_pct {
            parts.push((format!("Попадание в кэш: {pct}%"), false));
        }
        let font = FontId::proportional(11.5);
        let sep = "  ·  ";
        let sep_w = ui.painter().layout_no_wrap(sep.to_string(), font.clone(), MUTED).size().x;
        let mut total_w = 0.0_f32;
        for (i, (text, has_db)) in parts.iter().enumerate() {
            if i > 0 {
                total_w += if *has_db { 16.0 } else { sep_w };
            }
            if *has_db {
                total_w += 12.5 + 4.0;
            }
            total_w += ui.painter().layout_no_wrap(text.clone(), font.clone(), MUTED).size().x;
        }
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            ui.add_space(((width - total_w) * 0.5).max(0.0));
            for (i, (text, has_db)) in parts.iter().enumerate() {
                if i > 0 {
                    if *has_db {
                        ui.add_space(16.0);
                    } else {
                        ui.label(RichText::new(sep).size(11.5).color(MUTED));
                    }
                }
                if *has_db {
                    draw_icon(ui, Icon::Database, 12.5, MUTED);
                    ui.add_space(4.0);
                }
                ui.label(RichText::new(text).size(11.5).color(MUTED));
            }
        });
    }
}

impl eframe::App for DshApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        self.poll_chat(ui.ctx());
        egui::Panel::top("menu_bar")
            .exact_size(TOP_BAR_HEIGHT)
            .show_separator_line(false)
            .frame(
                egui::Frame::new()
                    .fill(BG)
                    .stroke(Stroke::NONE)
                    .inner_margin(egui::Margin::symmetric(4, 2)),
            )
            .show(ui, |ui| self.menu_bar(ui));
        if self.show_sidebar {
            egui::Panel::left("sidebar")
                .resizable(false)
                .exact_size(SIDEBAR_WIDTH)
                .show_separator_line(false)
                .frame(
                    egui::Frame::new()
                        .fill(SIDEBAR)
                        .stroke(Stroke::NONE)
                        .inner_margin(egui::Margin::symmetric(10, 8)),
                )
                .show(ui, |ui| self.sidebar(ui));
        }
        let has_messages = self
            .active_session
            .as_ref()
            .map(|session| !session.messages.is_empty())
            .unwrap_or(false);
        if has_messages {
            egui::Panel::bottom("composer_panel")
                .show_separator_line(false)
                .frame(
                    egui::Frame::new()
                        .fill(BG)
                        .stroke(Stroke::NONE)
                        .inner_margin(egui::Margin::symmetric(16, 8)),
                )
                .show(ui, |ui| {
                    let width = ui.available_width().min(COMPOSER_WIDTH);
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 0.0;
                        ui.add_space(((ui.available_width() - width) * 0.5).max(0.0));
                        ui.allocate_ui_with_layout(
                            vec2(width, 0.0),
                            egui::Layout::top_down(egui::Align::Min),
                            |ui| {
                                ui.spacing_mut().item_spacing.y = 0.0;
                                self.chat_doc_chips_row(ui, width);
                                ui.add_space(4.0);
                                self.composer(ui, width, true);
                                ui.add_space(7.0);
                                self.telemetry_bar(ui, width);
                            },
                        );
                    });
                });
        }
        egui::CentralPanel::default()
            .frame(
                egui::Frame::new()
                    .fill(BG)
                    .inner_margin(egui::Margin::symmetric(16, 10)),
            )
            .show(ui, |ui| self.conversation(ui));
        self.render_reasoning_popup(ui.ctx());
    }
}

fn configure_style(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();

    if let Ok(bytes) = std::fs::read(r"C:\Windows\Fonts\segoeui.ttf") {
        fonts.font_data.insert(
            "segoe".to_string(),
            std::sync::Arc::new(FontData::from_owned(bytes)),
        );
        fonts
            .families
            .entry(FontFamily::Proportional)
            .or_default()
            .insert(0, "segoe".to_string());
    }

    let prop_fallback = fonts
        .families
        .get(&FontFamily::Proportional)
        .cloned()
        .unwrap_or_default();

    if let Ok(bytes) = std::fs::read(r"C:\Windows\Fonts\seguisb.ttf")
        .or_else(|_| std::fs::read(r"C:\Windows\Fonts\segoeuib.ttf"))
    {
        fonts.font_data.insert(
            "segoe_semibold".to_string(),
            std::sync::Arc::new(FontData::from_owned(bytes)),
        );
        let mut semibold = vec!["segoe_semibold".to_string()];
        semibold.extend(prop_fallback.clone());
        fonts.families.insert(semibold_family(), semibold);
    } else {
        fonts.families.insert(semibold_family(), prop_fallback.clone());
    }

    if let Ok(bytes) = std::fs::read(r"C:\Windows\Fonts\segoeuii.ttf") {
        fonts.font_data.insert(
            "segoe_italic".to_string(),
            std::sync::Arc::new(FontData::from_owned(bytes)),
        );
        let mut italic = vec!["segoe_italic".to_string()];
        italic.extend(prop_fallback);
        fonts.families.insert(italic_family(), italic);
    } else {
        fonts.families.insert(italic_family(), prop_fallback);
    }

    if let Ok(bytes) = std::fs::read(r"C:\Windows\Fonts\consola.ttf") {
        fonts.font_data.insert(
            "consolas".to_string(),
            std::sync::Arc::new(FontData::from_owned(bytes)),
        );
        fonts
            .families
            .entry(FontFamily::Monospace)
            .or_default()
            .insert(0, "consolas".to_string());
    }

    ctx.set_fonts(fonts);
    let mut visuals = egui::Visuals::dark();
    visuals.panel_fill = BG;
    visuals.window_fill = BG;
    visuals.extreme_bg_color = COMPOSER;
    visuals.faint_bg_color = SIDEBAR;
    visuals.override_text_color = Some(TEXT);
    visuals.selection.bg_fill = Color32::from_rgb(45, 78, 132);
    visuals.widgets.inactive.bg_fill = Color32::from_rgb(38, 40, 45);
    visuals.widgets.inactive.weak_bg_fill = Color32::from_rgb(38, 40, 45);
    visuals.widgets.hovered.bg_fill = Color32::from_rgb(50, 53, 60);
    visuals.widgets.active.bg_fill = Color32::from_rgb(60, 64, 74);
    visuals.widgets.noninteractive.fg_stroke.color = TEXT;
    visuals.widgets.inactive.fg_stroke.color = TEXT;
    ctx.set_visuals(visuals);
    ctx.all_styles_mut(|style| {
        style.spacing.item_spacing = vec2(8.0, 5.0);
        style
            .text_styles
            .insert(TextStyle::Body, FontId::proportional(BODY_SIZE));
        style
            .text_styles
            .insert(TextStyle::Button, FontId::proportional(13.5));
        style
            .text_styles
            .insert(TextStyle::Monospace, FontId::monospace(13.0));
        style
            .text_styles
            .insert(TextStyle::Small, FontId::proportional(11.5));
    });
}

fn new_session_button(ui: &mut egui::Ui) -> bool {
    let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), 36.0), Sense::click());
    let fill = if response.hovered() {
        NEW_SESSION_HOVER
    } else {
        NEW_SESSION_BG
    };
    ui.painter().rect(
        rect,
        9.0,
        fill,
        Stroke::new(1.0, NEW_SESSION_BORDER),
        StrokeKind::Inside,
    );
    let galley = ui.painter().layout_no_wrap(
        "Новая сессия".to_string(),
        FontId::new(13.5, semibold_family()),
        Color32::WHITE,
    );
    let icon_size = 16.0;
    let total_w = icon_size + 8.0 + galley.size().x;
    let start_x = rect.center().x - total_w / 2.0;
    paint_icon(
        ui.painter(),
        Rect::from_center_size(
            pos2(start_x + icon_size / 2.0, rect.center().y),
            vec2(icon_size, icon_size),
        ),
        Icon::NewChat,
        Color32::WHITE,
    );
    ui.painter().galley(
        pos2(
            start_x + icon_size + 8.0,
            rect.center().y - galley.size().y / 2.0,
        ),
        galley,
        Color32::WHITE,
    );
    response.clicked()
}

fn workspace_header(ui: &mut egui::Ui, title: &str, accented: bool) -> bool {
    let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), 31.0), Sense::click());
    if response.hovered() {
        ui.painter().rect_filled(rect, 6.0, ROW_HOVER);
    }
    let text_color = if response.hovered() || accented {
        TEXT
    } else {
        TEXT_DIM
    };
    let icon_rect = Rect::from_center_size(pos2(rect.left() + 12.0, rect.center().y), vec2(15.5, 15.5));
    paint_icon(
        ui.painter(),
        icon_rect,
        Icon::Folder,
        if accented { FOLDER_ACTIVE } else { MUTED },
    );
    let font = FontId::proportional(13.0);
    let max_text_w = (rect.width() - 32.0).max(40.0);
    let shown = truncate_to_width(ui.painter(), title, font.clone(), max_text_w);
    let galley = ui.painter().layout_no_wrap(shown, font, text_color);
    ui.painter().galley(
        pos2(rect.left() + 26.0, rect.center().y - galley.size().y / 2.0),
        galley,
        text_color,
    );
    response.clicked()
}

fn nav_item(ui: &mut egui::Ui, icon: Icon, label: &str, badge: Option<&str>) {
    let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), 32.0), Sense::click());
    if response.hovered() {
        ui.painter().rect(
            rect,
            7.0,
            ROW_HOVER,
            Stroke::new(1.0, ROW_BORDER),
            StrokeKind::Inside,
        );
    }
    paint_icon(
        ui.painter(),
        Rect::from_center_size(pos2(rect.left() + 12.0, rect.center().y), vec2(15.0, 15.0)),
        icon,
        TEXT,
    );
    let galley =
        ui.painter()
            .layout_no_wrap(label.to_string(), FontId::proportional(13.5), TEXT);
    ui.painter().galley(
        pos2(rect.left() + 28.0, rect.center().y - galley.size().y / 2.0),
        galley,
        TEXT,
    );
    if let Some(badge) = badge {
        let badge_galley =
            ui.painter()
                .layout_no_wrap(badge.to_string(), FontId::proportional(12.0), MUTED);
        ui.painter().galley(
            pos2(
                rect.right() - badge_galley.size().x - 6.0,
                rect.center().y - badge_galley.size().y / 2.0,
            ),
            badge_galley,
            MUTED,
        );
    }
}

fn workspace_display_title(registry: &WorkspaceRegistry, workspace: &WorkspaceInfo) -> String {
    if registry.default_workspace_id.as_deref() == Some(workspace.id.as_str()) {
        "Рабочая область по умолчанию".to_string()
    } else {
        workspace.title.clone()
    }
}

fn model_base_name(config: &LlmConfig) -> String {
    match config.model.as_str() {
        "deepseek-v4.1-flash-1214-uncensored" => "DeepSeek V4.1 Flash 1214".to_string(),
        other => other.to_string(),
    }
}

fn reasoning_display_label(reasoning: Option<&str>) -> String {
    match reasoning {
        Some(effort) if !effort.is_empty() => capitalize(effort),
        _ => "По умолчанию".to_string(),
    }
}

#[allow(dead_code)]
fn model_display_name(config: &LlmConfig, reasoning: Option<&str>) -> String {
    format!(
        "{} {}",
        model_base_name(config),
        reasoning_display_label(reasoning)
    )
}

fn capitalize(text: &str) -> String {
    let mut chars = text.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().collect::<String>() + chars.as_str(),
        None => String::new(),
    }
}

fn derive_preview_title(text: &str) -> String {
    let clean = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if clean.is_empty() {
        "Новая сессия".to_string()
    } else {
        clean.chars().take(60).collect()
    }
}

fn preview_badge(ui: &mut egui::Ui) {
    let font = FontId::proportional(11.0);
    let text = "Предварительный просмотр";
    let text_galley = ui
        .painter()
        .layout_no_wrap(text.to_string(), font, BADGE_TEXT);
    let size = vec2(text_galley.size().x + 18.0, 22.0);
    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
    ui.painter().rect(
        rect,
        10.0,
        BADGE_BG,
        Stroke::new(1.0, BADGE_BORDER),
        StrokeKind::Inside,
    );
    ui.painter().galley(
        pos2(
            rect.center().x - text_galley.size().x * 0.5,
            rect.center().y - text_galley.size().y * 0.5 - 0.5,
        ),
        text_galley,
        BADGE_TEXT,
    );
}

fn session_matches(summary: &SessionSummary, query: &str) -> bool {
    if query.is_empty() {
        return true;
    }
    summary.title.to_lowercase().contains(query)
        || summary
            .cwd
            .to_string_lossy()
            .to_lowercase()
            .contains(query)
}

fn session_row(ui: &mut egui::Ui, summary: &SessionSummary, selected: bool) -> bool {
    let age = format_short_age(summary.updated_at_ms);
    let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), 32.0), Sense::click());
    if selected {
        ui.painter().rect_filled(rect, 7.0, ROW_ACTIVE);
    } else if response.hovered() {
        ui.painter().rect_filled(rect, 7.0, ROW_HOVER);
    }
    let age_galley = ui
        .painter()
        .layout_no_wrap(age, FontId::proportional(11.5), MUTED);
    let right_pad = age_galley.size().x + 14.0;
    let color = if selected { TEXT } else { TEXT_DIM };
    let font = FontId::proportional(13.0);
    let max_title_w = (rect.width() - 18.0 - right_pad).max(40.0);
    let title = truncate_to_width(ui.painter(), &summary.title, font.clone(), max_title_w);
    let title_galley = ui.painter().layout_no_wrap(title, font, color);
    ui.painter().galley(
        pos2(rect.left() + 18.0, rect.center().y - title_galley.size().y / 2.0),
        title_galley,
        color,
    );
    ui.painter().galley(
        pos2(
            rect.right() - age_galley.size().x - 6.0,
            rect.center().y - age_galley.size().y / 2.0,
        ),
        age_galley,
        MUTED,
    );
    response.clicked()
}

fn truncate_to_width(painter: &egui::Painter, text: &str, font: FontId, max_width: f32) -> String {
    if painter
        .layout_no_wrap(text.to_string(), font.clone(), TEXT)
        .size()
        .x
        <= max_width
    {
        return text.to_string();
    }
    let mut best = String::new();
    let mut candidate = String::new();
    for ch in text.chars() {
        candidate.push(ch);
        let probe = format!("{candidate}…");
        if painter
            .layout_no_wrap(probe.clone(), font.clone(), TEXT)
            .size()
            .x
            <= max_width
        {
            best = probe;
        } else {
            break;
        }
    }
    if best.is_empty() {
        "…".to_string()
    } else {
        best
    }
}

fn render_analysis_header(ui: &mut egui::Ui) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        draw_icon(ui, Icon::ModeAgent, 13.0, MUTED);
        ui.label(RichText::new("Анализ запроса").size(13.0).color(MUTED));
    });
    ui.add_space(8.0);
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 1.0), Sense::hover());
    ui.painter().line_segment(
        [
            pos2(rect.left(), rect.center().y),
            pos2(rect.right(), rect.center().y),
        ],
        Stroke::new(1.0, BORDER),
    );
    ui.add_space(10.0);
}

fn render_reasoning_block(
    ui: &mut egui::Ui,
    id: &str,
    title: &str,
    text: &str,
    expanded: &mut HashSet<String>,
    is_streaming: bool,
) {
    let open = expanded.contains(id);
    let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 26.0), Sense::click());
    if resp.hovered() {
        ui.painter().rect_filled(rect, 6.0, ROW_HOVER);
    }
    let color = if resp.hovered() {
        Color32::from_rgb(170, 186, 255)
    } else {
        REASONING_ACCENT
    };
    paint_icon(
        ui.painter(),
        Rect::from_center_size(
            pos2(rect.left() + 10.0, rect.center().y),
            vec2(13.0, 13.0),
        ),
        Icon::Sparkle,
        color,
    );
    let label = if is_streaming {
        format!("{title}…")
    } else {
        title.to_string()
    };
    let galley = ui
        .painter()
        .layout_no_wrap(label, FontId::proportional(13.0), color);
    ui.painter().galley(
        pos2(
            rect.left() + 24.0,
            rect.center().y - galley.size().y / 2.0,
        ),
        galley,
        color,
    );
    if resp.clicked() {
        if open {
            expanded.remove(id);
        } else {
            expanded.insert(id.to_string());
        }
    }
    if open {
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            ui.add_space(24.0);
            ui.add(
                egui::Label::new(
                    RichText::new(truncate(text, 8_000))
                        .size(13.0)
                        .color(MUTED),
                )
                .wrap(),
            );
        });
        ui.add_space(4.0);
    }
}

fn render_thinking_indicator(ui: &mut egui::Ui, elapsed_secs: u64) {
    ui.horizontal(|ui| {
        ui.add(egui::Spinner::new().size(14.0));
        ui.label(
            RichText::new(format!("Размышление… {} с", elapsed_secs.max(1)))
                .size(13.0)
                .color(MUTED),
        );
    });
}

fn render_trajectory_view(ui: &mut egui::Ui, session: &Session) {
    for message in &session.messages {
        let (label, color) = match message.role {
            Role::User => ("Вы", ACCENT),
            Role::Assistant => ("Ассистент", TEXT_DIM),
            Role::Tool => ("Инструмент", MUTED),
            Role::System => ("Система", MUTED),
        };
        ui.horizontal(|ui| {
            ui.label(RichText::new(label).size(12.0).strong().color(color));
            if let Some(turn) = message.turn {
                ui.label(RichText::new(format!("ход {turn}")).size(11.0).color(MUTED));
            }
            if let Some(step) = message.step {
                ui.label(RichText::new(format!("шаг {step}")).size(11.0).color(MUTED));
            }
            if message.time_ms > 0 {
                ui.label(
                    RichText::new(format_local_hm(message.time_ms))
                        .size(11.0)
                        .color(MUTED),
                );
            }
        });
        for block in &message.blocks {
            match block {
                MessageBlock::Text(text) => {
                    let preview = truncate(text, 400).replace('\n', " ");
                    ui.label(RichText::new(preview).size(13.0).color(TEXT_DIM));
                }
                MessageBlock::Reasoning(text) => {
                    ui.label(
                        RichText::new(format!(
                            "Размышления · {} симв.",
                            text.chars().count()
                        ))
                        .size(12.5)
                        .color(MUTED),
                    );
                }
                MessageBlock::ToolCall { name, .. } => {
                    ui.label(
                        RichText::new(format!("Вызов инструмента · {name}"))
                            .size(12.5)
                            .color(MUTED),
                    );
                }
                MessageBlock::ToolResult { name, text, .. } => {
                    let title = name
                        .as_deref()
                        .map(|name| format!("Результат · {name}"))
                        .unwrap_or_else(|| "Результат инструмента".to_string());
                    ui.label(
                        RichText::new(format!("{title} · {} симв.", text.chars().count()))
                            .size(12.5)
                            .color(MUTED),
                    );
                }
            }
        }
        ui.add_space(8.0);
    }
}

/// Рендер сообщений без тяжёлых рамок, с футером действий для ответов ассистента
fn render_message_clean(
    ui: &mut egui::Ui,
    message: &ChatMessage,
    col_width: f32,
    expanded_reasoning: &mut HashSet<String>,
) {
    ui.push_id(&message.id, |ui| match message.role {
        Role::User => {
            let text = message
                .blocks
                .iter()
                .filter_map(|block| match block {
                    MessageBlock::Text(text) => Some(text.as_str()),
                    _ => None,
                })
                .collect::<Vec<_>>()
                .join("\n");
            let max_w = (col_width * 0.78).max(160.0);
            let font = FontId::proportional(BODY_SIZE);
            let galley = ui
                .painter()
                .layout(truncate(&text, 12_000), font.clone(), TEXT, max_w);
            let bubble_w = (galley.size().x + 28.0).min(max_w + 28.0);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Min), |ui| {
                ui.allocate_ui_with_layout(
                    vec2(bubble_w, 0.0),
                    egui::Layout::top_down(egui::Align::Min),
                    |ui| {
                        ui.set_width(bubble_w);
                        egui::Frame::new()
                            .fill(CARD_USER)
                            .corner_radius(12.0)
                            .inner_margin(egui::Margin::symmetric(14, 10))
                            .show(ui, |ui| {
                                ui.set_width((bubble_w - 28.0).max(40.0));
                                ui.add(egui::Label::new(galley).wrap());
                            });
                        ui.add_space(4.0);
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if icon_button(ui, Icon::Copy, 12.0, MUTED)
                                .on_hover_text("Копировать сообщение")
                                .clicked()
                            {
                                ui.ctx().copy_text(text.clone());
                            }
                            ui.add_space(4.0);
                            ui.label(
                                RichText::new(format_local_hm(message.time_ms))
                                    .size(11.0)
                                    .color(MUTED),
                            );
                        });
                    },
                );
            });
        }
        Role::Assistant | Role::System => {
            let has_text = message
                .blocks
                .iter()
                .any(|block| matches!(block, MessageBlock::Text(_)));
            if has_text && message.role == Role::Assistant {
                render_analysis_header(ui);
            }
            let mut has_text_block = false;
            let mut copy_parts = Vec::new();
            for (block_index, block) in message.blocks.iter().enumerate() {
                match block {
                    MessageBlock::Text(text) => {
                        has_text_block = true;
                        copy_parts.push(text.as_str());
                        render_markdown(ui, &truncate(text, 12_000));
                    }
                    MessageBlock::Reasoning(text) => {
                        render_reasoning_block(
                            ui,
                            &format!("reasoning-{block_index}"),
                            "Глубокое размышление",
                            text,
                            expanded_reasoning,
                            false,
                        );
                    }
                    MessageBlock::ToolCall {
                        name, arguments, ..
                    } => {
                        egui::CollapsingHeader::new(
                            RichText::new(format!("Вызов инструмента · {name}"))
                                .size(12.5)
                                .color(MUTED),
                        )
                        .id_salt(("tool-call", block_index))
                        .default_open(false)
                        .show(ui, |ui| {
                            ui.add(
                                egui::Label::new(
                                    RichText::new(truncate(arguments, 6_000))
                                        .monospace()
                                        .size(12.5)
                                        .color(TEXT_DIM),
                                )
                                .wrap(),
                            );
                        });
                    }
                    MessageBlock::ToolResult { name, text, .. } => {
                        let title = name
                            .as_deref()
                            .map(|name| format!("Результат инструмента · {name}"))
                            .unwrap_or_else(|| "Результат инструмента".to_string());
                        egui::CollapsingHeader::new(
                            RichText::new(format!(
                                "{title} · {} симв.",
                                text.chars().count()
                            ))
                            .size(12.5)
                            .color(MUTED),
                        )
                        .id_salt(("tool-result", block_index))
                        .default_open(false)
                        .show(ui, |ui| {
                            ui.add(
                                egui::Label::new(
                                    RichText::new(truncate(text, 8_000))
                                        .monospace()
                                        .size(12.5)
                                        .color(TEXT_DIM),
                                )
                                .wrap(),
                            );
                        });
                    }
                }
            }
            if has_text_block && message.role == Role::Assistant && message.id != "streaming-assistant" {
                ui.add_space(6.0);
                let full_text = copy_parts.join("\n\n");
                render_assistant_footer(ui, message, &full_text);
            }
        }
        Role::Tool => {
            for (block_index, block) in message.blocks.iter().enumerate() {
                if let MessageBlock::ToolResult { name, text, .. } = block {
                    let title = name
                        .as_deref()
                        .map(|n| format!("Результат · {n}"))
                        .unwrap_or_else(|| "Результат инструмента".to_string());
                    egui::CollapsingHeader::new(
                        RichText::new(format!("{title} · {} симв.", text.chars().count()))
                            .size(12.5)
                            .color(MUTED),
                    )
                    .id_salt(("tool-only", block_index))
                    .default_open(false)
                    .show(ui, |ui| {
                        ui.add(
                            egui::Label::new(
                                RichText::new(truncate(text, 8_000))
                                    .monospace()
                                    .size(12.5)
                                    .color(TEXT_DIM),
                            )
                            .wrap(),
                        );
                    });
                }
            }
        }
    });
}

fn render_assistant_footer(ui: &mut egui::Ui, message: &ChatMessage, copy_text: &str) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 8.0;
        if icon_button(ui, Icon::Copy, 13.5, MUTED)
            .on_hover_text("Копировать ответ")
            .clicked()
        {
            ui.ctx().copy_text(copy_text.to_string());
        }
        let _ = icon_button(ui, Icon::ThumbUp, 13.5, MUTED);
        let _ = icon_button(ui, Icon::ThumbDown, 13.5, MUTED);
        let _ = icon_button(ui, Icon::Branch, 13.5, MUTED);
        ui.add_space(6.0);
        if let Some(tokens) = message.usage_tokens {
            ui.add_space(12.0);
            draw_icon(ui, Icon::Database, 12.5, MUTED);
            ui.add_space(3.0);
            ui.label(
                RichText::new(format!("Использование {} ток", format_compact_tokens(tokens)))
                    .size(11.5)
                    .color(MUTED),
            );
            ui.add_space(4.0);
        }
        let ts = format_local_hm(message.time_ms);
        if !ts.is_empty() {
            ui.label(RichText::new(ts).size(11.5).color(MUTED));
        }
    });
}

/// Рендерер Markdown: заголовки, абзацы, вложенные/нумерованные списки с висячим отступом,
/// блоки кода, **жирный** и `инлайн-код`.
enum ListMarker {
    Bullet,
    Number(String),
}

enum InlineSpan<'a> {
    Text {
        text: &'a str,
        bold: bool,
        italic: bool,
    },
    Code(&'a str),
    Link {
        label: &'a str,
        url: &'a str,
    },
}

fn parse_list_line(raw_line: &str) -> Option<(usize, ListMarker, &str)> {
    let trimmed_end = raw_line.trim_end();
    let trimmed_start = trimmed_end.trim_start();
    let leading_spaces = trimmed_end.len() - trimmed_start.len();
    let level = (leading_spaces / 2).min(3);
    if let Some(rest) = trimmed_start
        .strip_prefix("- ")
        .or_else(|| trimmed_start.strip_prefix("* "))
        .or_else(|| trimmed_start.strip_prefix("• "))
    {
        Some((level, ListMarker::Bullet, rest))
    } else {
        parse_numbered_item(trimmed_start).map(|(num, rest)| (level, ListMarker::Number(num), rest))
    }
}

fn link_icon(label: &str, url: &str) -> Option<Icon> {
    let strip = |s: &str| s.split(['?', '#']).next().unwrap_or(s).to_ascii_lowercase();
    let u = strip(url);
    let l = strip(label);
    if u.contains("github.com") {
        return Some(Icon::Github);
    }
    if [".png", ".jpg", ".jpeg", ".webp", ".gif", ".svg", ".bmp"]
        .iter()
        .any(|ext| l.ends_with(ext) || u.ends_with(ext))
    {
        return Some(Icon::Image);
    }
    if [".exe", ".zip", ".pdf", ".rs", ".toml", ".md", ".txt", ".json", ".csv", ".docx", ".xlsx"]
        .iter()
        .any(|ext| l.ends_with(ext) || u.ends_with(ext))
        || u.starts_with("file://")
    {
        return Some(Icon::FileDoc);
    }
    None
}

fn parse_inline_spans<'a>(input: &'a str) -> Vec<InlineSpan<'a>> {
    let bytes = input.as_bytes();
    let mut spans = Vec::new();
    let mut plain_start = 0usize;
    let mut i = 0usize;
    let flush = |spans: &mut Vec<InlineSpan<'a>>, s: usize, e: usize| {
        if e > s {
            spans.push(InlineSpan::Text {
                text: &input[s..e],
                bold: false,
                italic: false,
            });
        }
    };

    while i < bytes.len() {
        let rest = &input[i..];
        if bytes[i] == b'`' {
            // CommonMark: N открывающих ` закрываются ровно N бэктиками
            let run_len = bytes[i..].iter().take_while(|&&b| b == b'`').count();
            let mut j = i + run_len;
            let mut matched_end = None;
            while j < bytes.len() {
                if bytes[j] == b'`' {
                    let close_len = bytes[j..].iter().take_while(|&&b| b == b'`').count();
                    if close_len == run_len {
                        matched_end = Some(j);
                        break;
                    }
                    j += close_len;
                } else {
                    j += 1;
                }
            }
            if let Some(end) = matched_end {
                let mut code = &input[i + run_len..end];
                if code.len() >= 2
                    && code.starts_with(' ')
                    && code.ends_with(' ')
                    && code.bytes().any(|b| b != b' ')
                {
                    code = &code[1..code.len() - 1];
                }
                if !code.is_empty() {
                    flush(&mut spans, plain_start, i);
                    spans.push(InlineSpan::Code(code));
                    i = end + run_len;
                    plain_start = i;
                    continue;
                }
            }
            i += run_len;
            continue;
        }
        if rest.starts_with('[') {
            if let Some(cb) = rest.find("](") {
                if let Some(cp) = rest[cb + 2..].find(')') {
                    flush(&mut spans, plain_start, i);
                    spans.push(InlineSpan::Link {
                        label: &rest[1..cb],
                        url: &rest[cb + 2..cb + 2 + cp],
                    });
                    i += cb + 2 + cp + 1;
                    plain_start = i;
                    continue;
                }
            }
        } else if rest.starts_with("***") {
            if let Some(end) = rest[3..].find("***") {
                flush(&mut spans, plain_start, i);
                spans.push(InlineSpan::Text {
                    text: &rest[3..3 + end],
                    bold: true,
                    italic: true,
                });
                i += 3 + end + 3;
                plain_start = i;
                continue;
            }
        } else if rest.starts_with("**") {
            if let Some(end) = rest[2..].find("**") {
                flush(&mut spans, plain_start, i);
                spans.push(InlineSpan::Text {
                    text: &rest[2..2 + end],
                    bold: true,
                    italic: false,
                });
                i += 2 + end + 2;
                plain_start = i;
                continue;
            }
        } else if rest.starts_with('*') {
            if let Some(end) = rest[1..].find('*') {
                flush(&mut spans, plain_start, i);
                spans.push(InlineSpan::Text {
                    text: &rest[1..1 + end],
                    bold: false,
                    italic: true,
                });
                i += 1 + end + 1;
                plain_start = i;
                continue;
            }
        }
        i += rest.chars().next().map_or(1, char::len_utf8);
    }
    flush(&mut spans, plain_start, input.len());
    spans
}

fn split_word_tokens(text: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let mut start = 0usize;
    let mut seen_ws = false;
    for (idx, ch) in text.char_indices() {
        let is_ws = ch.is_whitespace();
        if seen_ws && !is_ws {
            out.push(&text[start..idx]);
            start = idx;
            seen_ws = false;
        } else if is_ws {
            seen_ws = true;
        }
    }
    if start < text.len() {
        out.push(&text[start..]);
    }
    out
}

fn render_inline_line(ui: &mut egui::Ui, input: &str, size: f32) {
    let spans = parse_inline_spans(input);
    let has_rich = spans
        .iter()
        .any(|s| matches!(s, InlineSpan::Code(_) | InlineSpan::Link { .. }));

    if !has_rich {
        let mut job = LayoutJob::default();
        for span in spans {
            if let InlineSpan::Text { text, bold, italic } = span {
                let (font_id, color) = match (bold, italic) {
                    (true, _) => (FontId::new(size, semibold_family()), Color32::from_rgb(246, 247, 250)),
                    (false, true) => (FontId::new(size, italic_family()), TEXT),
                    (false, false) => (FontId::proportional(size), TEXT),
                };
                append_inline_text(&mut job, text, font_id, color, Color32::TRANSPARENT);
            }
        }
        ui.add(egui::Label::new(job).wrap());
        return;
    }

    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
        for span in spans {
            match span {
                InlineSpan::Text { text, bold, italic } => {
                    let (font_id, color) = match (bold, italic) {
                        (true, _) => (FontId::new(size, semibold_family()), Color32::from_rgb(246, 247, 250)),
                        (false, true) => (FontId::new(size, italic_family()), TEXT),
                        (false, false) => (FontId::proportional(size), TEXT),
                    };
                    for chunk in split_word_tokens(text) {
                        let mut j = LayoutJob::default();
                        append_inline_text(&mut j, chunk, font_id.clone(), color, Color32::TRANSPARENT);
                        let g = ui.painter().layout_job(j);
                        ui.add(egui::Label::new(g));
                    }
                }
                InlineSpan::Code(code) => {
                    // Рисуем плашку в слоте точной высоты BODY_LINE_HEIGHT — ровная базовая линия без Frame-скачка
                    let code_font = FontId::proportional(size - 1.5);
                    let code_color = Color32::from_rgb(228, 230, 232);
                    let cg = ui.painter().layout_no_wrap(code.to_string(), code_font, code_color);
                    let pad_x = 5.0_f32;
                    let pill_w = cg.size().x + pad_x * 2.0;
                    let pill_h = 19.0_f32;
                    let (slot, _) = ui.allocate_exact_size(vec2(pill_w + 2.0, BODY_LINE_HEIGHT), Sense::hover());
                    let pill_rect = Rect::from_center_size(slot.center(), vec2(pill_w, pill_h));
                    ui.painter().rect(
                        pill_rect,
                        4.0,
                        Color32::from_rgb(44, 44, 43),
                        Stroke::new(1.0, Color32::from_rgb(54, 54, 52)),
                        StrokeKind::Inside,
                    );
                    ui.painter().galley(
                        pos2(
                            pill_rect.left() + pad_x,
                            pill_rect.center().y - cg.size().y * 0.5 - 0.5,
                        ),
                        cg,
                        code_color,
                    );
                }
                InlineSpan::Link { label, url } => {
                    let mut hovered = false;
                    let mut clicked = false;
                    if let Some(icon) = link_icon(label, url) {
                        let (icon_slot, icon_resp) =
                            ui.allocate_exact_size(vec2(17.0, BODY_LINE_HEIGHT), Sense::click());
                        paint_icon(
                            ui.painter(),
                            Rect::from_center_size(
                                pos2(icon_slot.left() + 6.5, icon_slot.center().y),
                                vec2(13.0, 13.0),
                            ),
                            icon,
                            ACCENT,
                        );
                        hovered |= icon_resp.hovered();
                        clicked |= icon_resp.clicked();
                    }
                    for chunk in split_word_tokens(label) {
                        let mut j = LayoutJob::default();
                        append_inline_text(&mut j, chunk, FontId::proportional(size), ACCENT, Color32::TRANSPARENT);
                        let g = ui.painter().layout_job(j);
                        let resp = ui.add(egui::Label::new(g).sense(Sense::click()));
                        hovered |= resp.hovered();
                        clicked |= resp.clicked();
                    }
                    if hovered {
                        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                    }
                    if clicked && url.starts_with("http") {
                        ui.ctx().open_url(egui::OpenUrl::new_tab(url));
                    }
                }
            }
        }
    });
}

fn render_markdown(ui: &mut egui::Ui, text: &str) {
    #[derive(Clone, Copy, PartialEq, Eq)]
    enum PrevBlock {
        None,
        Heading,
        List,
        Paragraph,
        Other,
    }

    let lines: Vec<&str> = text.lines().collect();
    let mut in_code_block = false;
    let mut code_lines: Vec<&str> = Vec::new();
    let mut prev = PrevBlock::None;

    ui.scope(|ui| {
        ui.spacing_mut().item_spacing.y = 0.0;

        for (idx, raw_line) in lines.iter().enumerate() {
            let trimmed_end = raw_line.trim_end();
            let trimmed_start = trimmed_end.trim_start();

            if trimmed_start.starts_with("```") {
                if in_code_block {
                    let code = code_lines.join("\n");
                    egui::Frame::new()
                        .fill(CODE_BG)
                        .corner_radius(8.0)
                        .inner_margin(egui::Margin::symmetric(12, 8))
                        .show(ui, |ui| {
                            ui.add(
                                egui::Label::new(
                                    RichText::new(code)
                                        .monospace()
                                        .size(13.0)
                                        .color(Color32::from_rgb(224, 228, 236)),
                                )
                                .wrap(),
                            );
                        });
                    ui.add_space(8.0);
                    code_lines.clear();
                    in_code_block = false;
                    prev = PrevBlock::Other;
                } else {
                    in_code_block = true;
                }
                continue;
            }

            if in_code_block {
                code_lines.push(trimmed_end);
                continue;
            }

            if trimmed_start.is_empty() {
                let next_is_list = lines[idx + 1..]
                    .iter()
                    .find(|l| !l.trim().is_empty())
                    .is_some_and(|l| parse_list_line(l).is_some());
                if prev == PrevBlock::List && !next_is_list {
                    ui.add_space(5.0);
                } else if prev == PrevBlock::Paragraph {
                    ui.add_space(3.0);
                }
                continue;
            }

            if matches!(trimmed_start, "---" | "***" | "___") {
                ui.add_space(6.0);
                let (rect, _) =
                    ui.allocate_exact_size(vec2(ui.available_width(), 1.0), Sense::hover());
                ui.painter().line_segment(
                    [pos2(rect.left(), rect.center().y), pos2(rect.right(), rect.center().y)],
                    Stroke::new(1.0, BORDER),
                );
                ui.add_space(8.0);
                prev = PrevBlock::Other;
                continue;
            }

            if let Some((level, heading)) = parse_heading(trimmed_start) {
                if prev != PrevBlock::None {
                    ui.add_space(if level <= 2 { 14.0 } else { 10.0 });
                }
                let size = match level {
                    1 => 20.0,
                    2 => 18.0,
                    _ => 15.5,
                };
                ui.add(
                    egui::Label::new(
                        RichText::new(heading)
                            .font(FontId::new(size, semibold_family()))
                            .color(Color32::WHITE),
                    )
                    .wrap(),
                );
                ui.add_space(8.0);
                prev = PrevBlock::Heading;
                continue;
            }

            if let Some((level, marker, content)) = parse_list_line(raw_line) {
                let indent = if level == 0 {
                    2.0
                } else {
                    20.0 + (level - 1) as f32 * 18.0
                };
                ui.horizontal_top(|ui| {
                    ui.spacing_mut().item_spacing.x = 0.0;
                    ui.add_space(indent);
                    match marker {
                        ListMarker::Bullet => {
                            let (mrect, _) =
                                ui.allocate_exact_size(vec2(14.0, BODY_LINE_HEIGHT), Sense::hover());
                            let center = pos2(mrect.left() + 5.0, mrect.top() + BODY_LINE_HEIGHT * 0.5);
                            if level == 0 {
                                ui.painter().circle_filled(center, 2.0, TEXT_DIM);
                            } else {
                                ui.painter()
                                    .circle_stroke(center, 2.2, Stroke::new(1.15, TEXT_DIM));
                            }
                        }
                        ListMarker::Number(num) => {
                            let mut mjob = LayoutJob::default();
                            append_inline_text(
                                &mut mjob,
                                &num,
                                FontId::proportional(BODY_SIZE),
                                TEXT_DIM,
                                Color32::TRANSPARENT,
                            );
                            let mgalley = ui.painter().layout_job(mjob);
                            let slot_w = 19.0_f32.max(mgalley.size().x + 5.0);
                            let (mrect, _) =
                                ui.allocate_exact_size(vec2(slot_w, BODY_LINE_HEIGHT), Sense::hover());
                            ui.painter().galley(
                                pos2(
                                    mrect.left(),
                                    mrect.top() + (BODY_LINE_HEIGHT - mgalley.size().y) * 0.5,
                                ),
                                mgalley,
                                TEXT_DIM,
                            );
                        }
                    }
                    let text_w = ui.available_width().max(80.0);
                    ui.allocate_ui_with_layout(
                        vec2(text_w, 0.0),
                        egui::Layout::top_down(egui::Align::Min),
                        |ui| render_inline_line(ui, content, BODY_SIZE),
                    );
                });
                ui.add_space(5.5);
                prev = PrevBlock::List;
            } else {
                render_inline_line(ui, trimmed_end, BODY_SIZE);
                ui.add_space(6.0);
                prev = PrevBlock::Paragraph;
            }
        }

        if in_code_block && !code_lines.is_empty() {
            let code = code_lines.join("\n");
            egui::Frame::new()
                .fill(CODE_BG)
                .corner_radius(8.0)
                .inner_margin(egui::Margin::symmetric(12, 8))
                .show(ui, |ui| {
                    ui.add(
                        egui::Label::new(
                            RichText::new(code)
                                .monospace()
                                .size(13.0)
                                .color(Color32::from_rgb(224, 228, 236)),
                        )
                        .wrap(),
                    );
                });
        }
    });
}

fn parse_heading(line: &str) -> Option<(usize, &str)> {
    let hashes = line.bytes().take_while(|&b| b == b'#').count();
    if (1..=6).contains(&hashes) {
        let rest = &line[hashes..];
        rest.strip_prefix(' ').map(|text| (hashes, text.trim()))
    } else {
        None
    }
}

fn parse_numbered_item(line: &str) -> Option<(String, &str)> {
    let dot = line.find(". ")?;
    if dot == 0 || dot > 3 {
        return None;
    }
    let num = &line[..dot];
    if num.bytes().all(|b| b.is_ascii_digit()) {
        Some((format!("{num}."), &line[dot + 2..]))
    } else {
        None
    }
}

fn append_inline_text(
    job: &mut LayoutJob,
    text: &str,
    font_id: FontId,
    color: Color32,
    background: Color32,
) {
    if text.is_empty() {
        return;
    }
    job.append(
        text,
        0.0,
        TextFormat {
            font_id,
            color,
            background,
            line_height: Some(BODY_LINE_HEIGHT),
            underline: Stroke::NONE,
            ..Default::default()
        },
    );
}

fn truncate(text: &str, max_chars: usize) -> String {
    let count = text.chars().count();
    if count <= max_chars {
        return text.to_string();
    }
    let mut out: String = text.chars().take(max_chars).collect();
    out.push_str(&format!("\n… ещё {} символов", count - max_chars));
    out
}

fn build_api_messages(session: &Session, new_text: &str) -> Vec<ApiMessage> {
    let mut history: Vec<ApiMessage> = Vec::new();
    for message in &session.messages {
        let role = match message.role {
            Role::User => "user",
            Role::Assistant => "assistant",
            Role::Tool | Role::System => continue,
        };
        let text = message
            .blocks
            .iter()
            .filter_map(|block| match block {
                MessageBlock::Text(text) => Some(text.as_str()),
                _ => None,
            })
            .collect::<Vec<_>>()
            .join("\n");
        if !text.trim().is_empty() {
            history.push(match role {
                "user" => ApiMessage::user(text),
                _ => ApiMessage::assistant(text),
            });
        }
    }
    if history.len() > 12 {
        history = history.split_off(history.len() - 12);
    }
    history.push(ApiMessage::user(new_text));
    history
}

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_millis() as i64)
        .unwrap_or(0)
}

fn format_compact_tokens(tokens: u64) -> String {
    if tokens >= 100_000_000 {
        format!("{}M", (tokens as f64 / 1_000_000.0).round() as u64)
    } else if tokens >= 1_000_000 {
        format!("{:.1}M", tokens as f64 / 1_000_000.0)
    } else if tokens >= 100_000 {
        format!("{}K", tokens / 1_000)
    } else if tokens >= 1_000 {
        format!("{:.1}K", tokens as f64 / 1_000.0)
    } else {
        tokens.to_string()
    }
}

#[cfg(windows)]
#[repr(C)]
#[derive(Clone, Copy)]
struct WinSystemTime {
    year: u16,
    month: u16,
    day_of_week: u16,
    day: u16,
    hour: u16,
    minute: u16,
    second: u16,
    milliseconds: u16,
}

#[cfg(windows)]
#[repr(C)]
#[derive(Clone, Copy)]
struct WinTimeZoneInformation {
    bias: i32,
    standard_name: [u16; 32],
    standard_date: WinSystemTime,
    standard_bias: i32,
    daylight_name: [u16; 32],
    daylight_date: WinSystemTime,
    daylight_bias: i32,
}

#[cfg(windows)]
#[link(name = "kernel32")]
unsafe extern "system" {
    fn GetTimeZoneInformation(lpTimeZoneInformation: *mut WinTimeZoneInformation) -> u32;
    fn SystemTimeToTzSpecificLocalTime(
        lpTimeZoneInformation: *const WinTimeZoneInformation,
        lpUniversalTime: *const WinSystemTime,
        lpLocalTime: *mut WinSystemTime,
    ) -> i32;
}

#[cfg(windows)]
fn current_time_zone() -> Option<&'static WinTimeZoneInformation> {
    static TZ: OnceLock<Option<WinTimeZoneInformation>> = OnceLock::new();
    TZ.get_or_init(|| {
        let mut tz = std::mem::MaybeUninit::<WinTimeZoneInformation>::zeroed();
        let result = unsafe { GetTimeZoneInformation(tz.as_mut_ptr()) };
        if result == u32::MAX {
            None
        } else {
            Some(unsafe { tz.assume_init() })
        }
    })
    .as_ref()
}

fn local_time_parts(time_ms: i64) -> Option<(u32, u32, u32, u32)> {
    if time_ms <= 0 {
        return None;
    }
    let total_secs = time_ms / 1000;
    let days = total_secs.div_euclid(86_400);
    let secs_of_day = total_secs.rem_euclid(86_400);
    let (year, month, day) = civil_from_days(days);
    let hour = (secs_of_day / 3600) as u32;
    let minute = ((secs_of_day % 3600) / 60) as u32;
    #[cfg(windows)]
    {
        let utc = WinSystemTime {
            year: year as u16,
            month: month as u16,
            day_of_week: 0,
            day: day as u16,
            hour: hour as u16,
            minute: minute as u16,
            second: (secs_of_day % 60) as u16,
            milliseconds: 0,
        };
        let tz_ptr = current_time_zone()
            .map(|tz| tz as *const WinTimeZoneInformation)
            .unwrap_or(std::ptr::null());
        let mut local = std::mem::MaybeUninit::<WinSystemTime>::zeroed();
        let ok = unsafe { SystemTimeToTzSpecificLocalTime(tz_ptr, &utc, local.as_mut_ptr()) };
        if ok != 0 {
            let l = unsafe { local.assume_init() };
            return Some((
                l.year as u32,
                l.month as u32,
                l.day as u32,
                l.hour as u32 * 60 + l.minute as u32,
            ));
        }
    }
    Some((year as u32, month, day, hour * 60 + minute))
}

fn format_local_hm(time_ms: i64) -> String {
    match local_time_parts(time_ms) {
        Some((_, _, _, minutes)) => format!("{:02}:{:02}", minutes / 60, minutes % 60),
        None => String::new(),
    }
}

#[allow(dead_code)]
fn format_local_short(time_ms: i64) -> String {
    match local_time_parts(time_ms) {
        Some((_, month, day, minutes)) => {
            format!("{month}/{day} {:02}:{:02}", minutes / 60, minutes % 60)
        }
        None => String::new(),
    }
}

/// Форматирует epoch-мс в `M/D HH:MM` (UTC, без внешних зависимостей вроде `chrono`).
#[allow(dead_code)]
fn format_short_timestamp(time_ms: i64) -> String {
    if time_ms <= 0 {
        return String::new();
    }
    let total_secs = time_ms / 1000;
    let days = total_secs.div_euclid(86_400);
    let secs_of_day = total_secs.rem_euclid(86_400);
    let hour = secs_of_day / 3600;
    let minute = (secs_of_day % 3600) / 60;
    let (_, month, day) = civil_from_days(days);
    format!("{month}/{day} {hour:02}:{minute:02}")
}

fn civil_from_days(z: i64) -> (i64, u32, u32) {
    let z = z + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (y + i64::from(m <= 2), m as u32, d as u32)
}

fn format_short_age(time_ms: i64) -> String {
    if time_ms <= 0 {
        return String::new();
    }
    let diff_sec = ((now_ms() - time_ms) / 1000).max(0);
    if diff_sec < 60 {
        "now".to_string()
    } else if diff_sec < 3600 {
        format!("{}мин", diff_sec / 60)
    } else if diff_sec < 86_400 {
        format!("{}h", diff_sec / 3600)
    } else if diff_sec < 86_400 * 30 {
        format!("{}d", diff_sec / 86_400)
    } else {
        format!("{}mo", diff_sec / (86_400 * 30))
    }
}
