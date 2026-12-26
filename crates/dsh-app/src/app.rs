use std::collections::HashSet;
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

// Палитра, откалиброванная под оригинальный Electron/Web DSH
const BG: Color32 = Color32::from_rgb(23, 23, 25);
const SIDEBAR: Color32 = Color32::from_rgb(18, 18, 20);
const BORDER: Color32 = Color32::from_rgb(35, 35, 39);
const COMPOSER: Color32 = Color32::from_rgb(40, 41, 45);
const COMPOSER_BORDER: Color32 = Color32::from_rgb(52, 54, 60);
const NEW_SESSION_BG: Color32 = Color32::from_rgb(66, 69, 75);
const NEW_SESSION_HOVER: Color32 = Color32::from_rgb(78, 82, 90);
const ROW_ACTIVE: Color32 = Color32::from_rgb(43, 45, 52);
const ROW_HOVER: Color32 = Color32::from_rgb(30, 31, 36);
const CARD_USER: Color32 = Color32::from_rgb(36, 38, 43);
const CARD_ENV: Color32 = Color32::from_rgb(30, 31, 35);
const CODE_BG: Color32 = Color32::from_rgb(46, 48, 55);
const ACCENT: Color32 = Color32::from_rgb(96, 148, 236);
const FOLDER_ACTIVE: Color32 = Color32::from_rgb(92, 144, 224);
const MUTED: Color32 = Color32::from_rgb(148, 152, 162);
const TEXT_DIM: Color32 = Color32::from_rgb(204, 208, 216);
const TEXT: Color32 = Color32::from_rgb(236, 238, 242);

// Геометрия и типографика
const SIDEBAR_WIDTH: f32 = 280.0;
const TOP_BAR_HEIGHT: f32 = 38.0;
const COMPOSER_WIDTH: f32 = 720.0;
const MESSAGE_COL_WIDTH: f32 = 620.0;
const BODY_SIZE: f32 = 14.5;
const BODY_LINE_HEIGHT: f32 = 22.0;

fn semibold_family() -> FontFamily {
    FontFamily::Name("semibold".into())
}

#[derive(Clone, Copy)]
enum Icon {
    Grid,
    Sparkle,
    Clock,
    MoreGrid,
    Search,
    Sort,
    Plus,
    PlusCircle,
    Folder,
    FolderFilled,
    FolderPlus,
    ChevronDown,
    Sliders,
    Doc,
    Settings,
    SidebarPanel,
    CollapseLeft,
    HeroBubble,
    ArrowUp,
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
}

fn paint_icon(painter: &egui::Painter, rect: Rect, icon: Icon, color: Color32) {
    let c = rect.center();
    let s = rect.width().min(rect.height()) * 0.5;
    let stroke = Stroke::new(1.5, color);
    let thin = Stroke::new(1.35, color);

    match icon {
        Icon::Grid => {
            let gap = s * 0.14;
            let box_s = s * 0.64;
            for dx in [-1.0, 1.0] {
                for dy in [-1.0, 1.0] {
                    let min = pos2(
                        c.x + if dx < 0.0 { -gap - box_s } else { gap },
                        c.y + if dy < 0.0 { -gap - box_s } else { gap },
                    );
                    painter.rect_stroke(
                        Rect::from_min_size(min, vec2(box_s, box_s)),
                        1.8,
                        stroke,
                        StrokeKind::Inside,
                    );
                }
            }
        }
        Icon::Sparkle => {
            let r_out = s * 0.86;
            let r_in = s * 0.25;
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
            painter.add(egui::Shape::closed_line(pts, stroke));
        }
        Icon::Clock => {
            painter.circle_stroke(c, s * 0.78, stroke);
            painter.line_segment([c, pos2(c.x, c.y - s * 0.44)], stroke);
            painter.line_segment([c, pos2(c.x + s * 0.34, c.y + s * 0.18)], stroke);
        }
        Icon::MoreGrid => {
            let r = 1.65;
            let d = s * 0.44;
            for dx in [-d, d] {
                for dy in [-d, d] {
                    painter.circle_filled(pos2(c.x + dx, c.y + dy), r, color);
                }
            }
        }
        Icon::Search => {
            let center = pos2(c.x - s * 0.12, c.y - s * 0.12);
            let r = s * 0.54;
            painter.circle_stroke(center, r, stroke);
            painter.line_segment(
                [
                    pos2(center.x + r * 0.7, center.y + r * 0.7),
                    pos2(c.x + s * 0.78, c.y + s * 0.78),
                ],
                stroke,
            );
        }
        Icon::Sort => {
            for (i, w) in [0.78, 0.54, 0.32].iter().enumerate() {
                let y = c.y + (i as f32 - 1.0) * s * 0.44;
                painter.line_segment(
                    [pos2(c.x - s * 0.75, y), pos2(c.x - s * 0.75 + s * 1.5 * w, y)],
                    stroke,
                );
            }
        }
        Icon::Plus => {
            let r = s * 0.65;
            painter.line_segment([pos2(c.x - r, c.y), pos2(c.x + r, c.y)], stroke);
            painter.line_segment([pos2(c.x, c.y - r), pos2(c.x, c.y + r)], stroke);
        }
        Icon::PlusCircle => {
            painter.circle_stroke(c, s * 0.8, stroke);
            let r = s * 0.4;
            painter.line_segment([pos2(c.x - r, c.y), pos2(c.x + r, c.y)], stroke);
            painter.line_segment([pos2(c.x, c.y - r), pos2(c.x, c.y + r)], stroke);
        }
        Icon::Folder => {
            let left = c.x - s * 0.8;
            let right = c.x + s * 0.8;
            let top = c.y - s * 0.62;
            let bottom = c.y + s * 0.62;
            let pts = vec![
                pos2(left, top),
                pos2(c.x - s * 0.14, top),
                pos2(c.x + s * 0.08, top + s * 0.25),
                pos2(right, top + s * 0.25),
                pos2(right, bottom),
                pos2(left, bottom),
            ];
            painter.add(egui::Shape::closed_line(pts, stroke));
        }
        Icon::FolderFilled => {
            let left = c.x - s * 0.84;
            let top = c.y - s * 0.66;
            let tab = Rect::from_min_size(pos2(left, top), vec2(s * 0.72, s * 0.38));
            let body = Rect::from_min_size(pos2(left, top + s * 0.24), vec2(s * 1.68, s * 1.08));
            painter.rect_filled(tab, 1.3, color);
            painter.rect_filled(body, 1.6, color);
        }
        Icon::FolderPlus => {
            let r = Rect::from_center_size(c, vec2(s * 1.52, s * 1.52));
            painter.rect_stroke(r, 3.0, thin, StrokeKind::Inside);
            let p = s * 0.38;
            painter.line_segment([pos2(c.x - p, c.y), pos2(c.x + p, c.y)], stroke);
            painter.line_segment([pos2(c.x, c.y - p), pos2(c.x, c.y + p)], stroke);
        }
        Icon::ChevronDown => {
            let w = s * 0.46;
            let h = s * 0.26;
            painter.line_segment([pos2(c.x - w, c.y - h), pos2(c.x, c.y + h)], thin);
            painter.line_segment([pos2(c.x, c.y + h), pos2(c.x + w, c.y - h)], thin);
        }
        Icon::Sliders => {
            for (i, knob_x) in [-0.26_f32, 0.3].iter().enumerate() {
                let y = c.y + if i == 0 { -s * 0.32 } else { s * 0.32 };
                painter.line_segment([pos2(c.x - s * 0.75, y), pos2(c.x + s * 0.75, y)], thin);
                painter.circle_filled(pos2(c.x + s * knob_x, y), 2.2, color);
            }
        }
        Icon::Doc => {
            let r = Rect::from_center_size(c, vec2(s * 1.28, s * 1.58));
            painter.rect_stroke(r, 2.0, stroke, StrokeKind::Inside);
            painter.rect_filled(
                Rect::from_min_size(r.min, vec2(r.width(), r.height() * 0.22)),
                1.2,
                color,
            );
            painter.line_segment(
                [
                    pos2(r.left() + 2.8, c.y + s * 0.04),
                    pos2(r.right() - 2.8, c.y + s * 0.04),
                ],
                thin,
            );
            painter.line_segment(
                [
                    pos2(r.left() + 2.8, c.y + s * 0.36),
                    pos2(r.right() - 4.2, c.y + s * 0.36),
                ],
                thin,
            );
        }
        Icon::Settings => {
            painter.circle_stroke(c, s * 0.36, stroke);
            for i in 0..8 {
                let a = (i as f32) * std::f32::consts::FRAC_PI_4;
                let dir = vec2(a.cos(), a.sin());
                painter.line_segment([c + dir * (s * 0.52), c + dir * (s * 0.84)], stroke);
            }
        }
        Icon::SidebarPanel => {
            let r = Rect::from_center_size(c, vec2(s * 1.66, s * 1.38));
            painter.rect_stroke(r, 2.4, stroke, StrokeKind::Inside);
            let split_x = r.left() + r.width() * 0.36;
            painter.line_segment([pos2(split_x, r.top()), pos2(split_x, r.bottom())], thin);
        }
        Icon::CollapseLeft => {
            let w = s * 0.36;
            let h = s * 0.46;
            for offset in [-s * 0.24, s * 0.22] {
                painter.line_segment(
                    [pos2(c.x + offset + w, c.y - h), pos2(c.x + offset, c.y)],
                    thin,
                );
                painter.line_segment(
                    [pos2(c.x + offset, c.y), pos2(c.x + offset + w, c.y + h)],
                    thin,
                );
            }
        }
        Icon::HeroBubble => {
            let r = s * 0.72;
            let rect = Rect::from_center_size(pos2(c.x + r * 0.1, c.y), vec2(r * 2.0, r * 1.4));
            let st = Stroke::new(2.1, color);
            painter.rect_stroke(rect, r * 0.68, st, StrokeKind::Inside);
            painter.circle_filled(pos2(rect.center().x + r * 0.42, c.y - r * 0.08), 2.1, color);
            painter.line_segment(
                [pos2(rect.left() - r * 0.34, c.y - r * 0.3), pos2(rect.left(), c.y)],
                st,
            );
            painter.line_segment(
                [pos2(rect.left() - r * 0.34, c.y + r * 0.3), pos2(rect.left(), c.y)],
                st,
            );
        }
        Icon::ArrowUp => {
            let h = s * 0.56;
            let w = s * 0.44;
            let st = Stroke::new(1.85, color);
            painter.line_segment([pos2(c.x, c.y + h), pos2(c.x, c.y - h)], st);
            painter.line_segment([pos2(c.x - w, c.y - h + w), pos2(c.x, c.y - h)], st);
            painter.line_segment([pos2(c.x + w, c.y - h + w), pos2(c.x, c.y - h)], st);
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
                pos2(c.x, c.y - s * 0.8),
                pos2(c.x + s * 0.66, c.y - s * 0.48),
                pos2(c.x + s * 0.52, c.y + s * 0.35),
                pos2(c.x, c.y + s * 0.8),
                pos2(c.x - s * 0.52, c.y + s * 0.35),
                pos2(c.x - s * 0.66, c.y - s * 0.48),
            ];
            painter.add(egui::Shape::closed_line(pts, stroke));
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
                painter.circle_filled(pos2(c.x + s * dx, c.y), 1.45, color);
            }
        }
        Icon::Copy => {
            let back = Rect::from_center_size(pos2(c.x - s * 0.16, c.y - s * 0.16), vec2(s * 0.9, s * 1.05));
            let front = Rect::from_center_size(pos2(c.x + s * 0.18, c.y + s * 0.18), vec2(s * 0.9, s * 1.05));
            painter.rect_stroke(back, 1.5, thin, StrokeKind::Inside);
            painter.rect_filled(front, 1.5, BG);
            painter.rect_stroke(front, 1.5, thin, StrokeKind::Inside);
        }
        Icon::ThumbUp => {
            let base = Rect::from_min_size(pos2(c.x - s * 0.68, c.y - s * 0.12), vec2(s * 0.34, s * 0.78));
            let hand = Rect::from_min_size(pos2(c.x - s * 0.28, c.y - s * 0.18), vec2(s * 0.95, s * 0.84));
            painter.rect_stroke(base, 1.0, thin, StrokeKind::Inside);
            painter.rect_stroke(hand, 2.0, thin, StrokeKind::Inside);
            painter.line_segment(
                [pos2(c.x - s * 0.12, c.y - s * 0.18), pos2(c.x + s * 0.08, c.y - s * 0.72)],
                thin,
            );
        }
        Icon::ThumbDown => {
            let base = Rect::from_min_size(pos2(c.x - s * 0.68, c.y - s * 0.66), vec2(s * 0.34, s * 0.78));
            let hand = Rect::from_min_size(pos2(c.x - s * 0.28, c.y - s * 0.66), vec2(s * 0.95, s * 0.84));
            painter.rect_stroke(base, 1.0, thin, StrokeKind::Inside);
            painter.rect_stroke(hand, 2.0, thin, StrokeKind::Inside);
            painter.line_segment(
                [pos2(c.x - s * 0.12, c.y + s * 0.18), pos2(c.x + s * 0.08, c.y + s * 0.72)],
                thin,
            );
        }
        Icon::Branch => {
            painter.circle_stroke(pos2(c.x - s * 0.42, c.y - s * 0.42), s * 0.24, thin);
            painter.circle_stroke(pos2(c.x - s * 0.42, c.y + s * 0.48), s * 0.24, thin);
            painter.circle_stroke(pos2(c.x + s * 0.45, c.y - s * 0.18), s * 0.24, thin);
            painter.line_segment([pos2(c.x - s * 0.42, c.y - s * 0.18), pos2(c.x - s * 0.42, c.y + s * 0.24)], thin);
            painter.line_segment([pos2(c.x - s * 0.2, c.y - s * 0.28), pos2(c.x + s * 0.22, c.y - s * 0.22)], thin);
        }
    }
}

fn draw_icon(ui: &mut egui::Ui, icon: Icon, size: f32, color: Color32) {
    let (rect, _) = ui.allocate_exact_size(vec2(size, size), Sense::hover());
    paint_icon(ui.painter(), rect, icon, color);
}

fn draw_model_chip(ui: &mut egui::Ui, label: &str, show_badge: bool) {
    let font = FontId::proportional(13.0);
    let text_size = ui
        .painter()
        .layout_no_wrap(label.to_string(), font.clone(), TEXT_DIM)
        .size();
    let badge_w = if show_badge { 17.0 + 6.0 } else { 0.0 };
    let chevron_w = 11.0;
    let gap = 6.0;
    let total_w = badge_w + text_size.x + gap + chevron_w;
    let (rect, resp) = ui.allocate_exact_size(vec2(total_w, 22.0), Sense::click());
    let text_color = if resp.hovered() { TEXT } else { TEXT_DIM };
    let mut x = rect.left();
    if show_badge {
        let badge_rect = Rect::from_center_size(pos2(x + 8.5, rect.center().y), vec2(17.0, 14.0));
        ui.painter()
            .rect_filled(badge_rect, 4.0, Color32::from_rgb(68, 118, 224));
        let d_galley = ui.painter().layout_no_wrap(
            "D".to_string(),
            FontId::new(9.5, semibold_family()),
            Color32::WHITE,
        );
        ui.painter().galley(
            pos2(
                badge_rect.center().x - d_galley.size().x * 0.5,
                badge_rect.center().y - d_galley.size().y * 0.5 - 0.5,
            ),
            d_galley,
            Color32::WHITE,
        );
        x += badge_w;
    }
    let galley = ui.painter().layout_no_wrap(label.to_string(), font, text_color);
    let text_w = galley.size().x;
    ui.painter().galley(
        pos2(x, rect.center().y - galley.size().y * 0.5),
        galley,
        text_color,
    );
    x += text_w + gap;
    paint_icon(
        ui.painter(),
        Rect::from_center_size(pos2(x + chevron_w * 0.5, rect.center().y + 1.0), vec2(11.0, 11.0)),
        Icon::ChevronDown,
        if resp.hovered() { TEXT } else { MUTED },
    );
}

fn draw_doc_chip(ui: &mut egui::Ui, label: &str) {
    let font = FontId::proportional(13.0);
    let text_size = ui
        .painter()
        .layout_no_wrap(label.to_string(), font.clone(), TEXT_DIM)
        .size();
    let icon_size = 14.0;
    let gap = 5.0;
    let (rect, resp) =
        ui.allocate_exact_size(vec2(icon_size + gap + text_size.x, 20.0), Sense::click());
    let color = if resp.hovered() { TEXT } else { TEXT_DIM };
    let galley = ui.painter().layout_no_wrap(label.to_string(), font, color);
    paint_icon(
        ui.painter(),
        Rect::from_center_size(
            pos2(rect.left() + icon_size * 0.5, rect.center().y),
            vec2(icon_size, icon_size),
        ),
        Icon::Doc,
        color,
    );
    ui.painter().galley(
        pos2(
            rect.left() + icon_size + gap,
            rect.center().y - galley.size().y * 0.5,
        ),
        galley,
        color,
    );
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

fn window_control_button(ui: &mut egui::Ui, icon: Icon, is_close: bool) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(vec2(40.0, TOP_BAR_HEIGHT - 4.0), Sense::click());
    if response.hovered() {
        let hover_bg = if is_close {
            Color32::from_rgb(196, 43, 28)
        } else {
            Color32::from_rgb(42, 44, 50)
        };
        ui.painter().rect_filled(rect, 0.0, hover_bg);
    }
    let color = if response.hovered() { TEXT } else { MUTED };
    paint_icon(
        ui.painter(),
        Rect::from_center_size(rect.center(), vec2(12.5, 12.5)),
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
    runtime: tokio::runtime::Runtime,
    client: reqwest::Client,
    chat_rx: Option<tokio::sync::mpsc::UnboundedReceiver<ChatEvent>>,
    is_streaming: bool,
    live_text: String,
    live_reasoning: String,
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
            runtime,
            client,
            chat_rx: None,
            is_streaming: false,
            live_text: String::new(),
            live_reasoning: String::new(),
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
        let reasoning = self
            .llm_config
            .as_ref()
            .and_then(|config| config.reasoning_effort.as_deref());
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
                    self.finish_assistant_message(None);
                    self.is_streaming = false;
                    self.chat_rx = None;
                    self.status = "Ответ получен".to_string();
                    self.persist_turn();
                }
                ChatEvent::Error(message) => {
                    self.finish_assistant_message(None);
                    self.is_streaming = false;
                    self.chat_rx = None;
                    self.status = format!("Ошибка LLM: {message}");
                    self.persist_turn();
                }
            }
        }
        if self.is_streaming {
            ctx.request_repaint_after(Duration::from_millis(50));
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
        let Some(config) = self.llm_config.clone() else {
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
        let Some(session) = self.active_session.as_mut() else {
            self.status = "Сначала выберите сессию".to_string();
            return;
        };
        let mut messages = build_api_messages(session, &text);
        let cwd = session.cwd.clone();
        self.turn_start_message_index = Some(session.messages.len());
        let user_time = now_ms();
        session.messages.push(ChatMessage {
            id: format!("local-user-{user_time}"),
            role: Role::User,
            time_ms: user_time,
            turn: None,
            step: None,
            usage_tokens: None,
            blocks: vec![MessageBlock::Text(text)],
        });
        self.composer_text.clear();
        self.live_text.clear();
        self.live_reasoning.clear();
        self.is_streaming = true;
        self.status = format!("Запрос к {}/{}…", config.provider, config.model);
        let (tx, rx) = tokio::sync::mpsc::unbounded_channel();
        self.chat_rx = Some(rx);
        let client = self.client.clone();
        self.runtime.spawn(async move {
            let _ = run_turn(&client, &config, &mut messages, &cwd, tx).await;
        });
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
            if icon_button(ui, Icon::SidebarPanel, 15.5, TEXT_DIM).clicked() {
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
                if window_control_button(ui, Icon::Close, true).clicked() {
                    ui.send_viewport_cmd(ViewportCommand::Close);
                }
                if window_control_button(ui, Icon::Maximize, false).clicked() {
                    let maximized = ui.input(|i| i.viewport().maximized.unwrap_or(false));
                    ui.send_viewport_cmd(ViewportCommand::Maximized(!maximized));
                }
                if window_control_button(ui, Icon::Minimize, false).clicked() {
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
        ui.add_space(12.0);
        nav_item(ui, Icon::Grid, "Workbenches", Some("Sessions"));
        nav_item(ui, Icon::Sparkle, "Плагины", None);
        nav_item(ui, Icon::Clock, "Задачи автоматизации", None);
        nav_item(ui, Icon::MoreGrid, "Ещё", None);
        ui.add_space(14.0);
        ui.horizontal(|ui| {
            ui.add_space(6.0);
            ui.label(RichText::new("Рабочие пространства").size(12.5).color(MUTED));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 0.0;
                let _ = icon_button(ui, Icon::FolderPlus, 14.0, MUTED);
                let _ = icon_button(ui, Icon::Sort, 13.5, MUTED);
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
                            vec2(ui.available_width(), 26.0),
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
                    draw_icon(ui, Icon::Settings, 15.5, TEXT_DIM);
                    ui.add_space(2.0);
                    ui.label(RichText::new("Настройки").size(13.5).color(TEXT_DIM));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.spacing_mut().item_spacing.x = 0.0;
                        if icon_button(ui, Icon::CollapseLeft, 14.0, MUTED).clicked() {
                            self.show_sidebar = false;
                        }
                        let search_color = if self.search_open { ACCENT } else { MUTED };
                        if icon_button(ui, Icon::Search, 14.0, search_color).clicked() {
                            self.search_open = !self.search_open;
                        }
                    });
                },
            );
        });

        // Тонкая вертикальная линия только справа, без рамки по внешнему периметру окна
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
                Icon::SidebarPanel,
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
        let top = ((ui.available_height() - 260.0) * 0.48).max(28.0);
        ui.add_space(top);

        // Точное центрирование заголовка и бейджа по измеренной ширине
        let title_galley = ui.painter().layout_no_wrap(
            "В неизвестность".to_string(),
            FontId::new(27.0, semibold_family()),
            TEXT,
        );
        let badge_galley = ui.painter().layout_no_wrap(
            "предварительный просмотр".to_string(),
            FontId::proportional(11.5),
            Color32::from_rgb(178, 182, 192),
        );
        let hero_icon_w = 34.0;
        let gap_1 = 8.0;
        let gap_2 = 10.0;
        let badge_w = badge_galley.size().x + 14.0;
        let hero_total_w = hero_icon_w + gap_1 + title_galley.size().x + gap_2 + badge_w;
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            ui.add_space(((ui.available_width() - hero_total_w) * 0.5).max(0.0));
            draw_icon(ui, Icon::HeroBubble, hero_icon_w, TEXT);
            ui.add_space(gap_1);
            ui.label(
                RichText::new("В неизвестность")
                    .font(FontId::new(27.0, semibold_family()))
                    .color(TEXT),
            );
            ui.add_space(gap_2);
            preview_badge(ui);
        });

        ui.add_space(26.0);
        let content_width = ui.available_width().min(COMPOSER_WIDTH);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            ui.add_space(((ui.available_width() - content_width) * 0.5).max(0.0));
            ui.allocate_ui_with_layout(
                vec2(content_width, 0.0),
                egui::Layout::top_down(egui::Align::Min),
                |ui| {
                    self.settings_row(ui, content_width);
                    ui.add_space(10.0);
                    self.composer(ui, content_width, false);
                },
            );
        });
    }

    fn messages_view(&mut self, ui: &mut egui::Ui) {
        let Some(session) = &self.active_session else {
            return;
        };

        // Шапка чата
        ui.horizontal(|ui| {
            let short_title = truncate_to_width(
                ui.painter(),
                &session.title,
                FontId::new(15.0, semibold_family()),
                290.0,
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
                if icon_button(ui, Icon::SidebarPanel, 15.5, MUTED).clicked() {
                    self.show_sidebar = !self.show_sidebar;
                }
                let _ = icon_button(ui, Icon::MoreDots, 15.0, MUTED);
                let _ = boxed_icon_button(ui, Icon::MenuLines, 14.0, TEXT_DIM);
            });
        });

        ui.add_space(8.0);
        // Вкладки: Чат / Траектория / ... (подчёркивание вплотную к линии-разделителю)
        let mut active_tab_span: Option<(f32, f32)> = None;
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 20.0;
            let chat_resp = ui.label(
                RichText::new("Чат")
                    .font(FontId::new(13.5, semibold_family()))
                    .color(ACCENT),
            );
            active_tab_span = Some((chat_resp.rect.left(), chat_resp.rect.right()));
            ui.label(RichText::new("Траектория").size(13.5).color(MUTED));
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

        let mut env_title: Option<String> = None;
        let mut env_path: Option<String> = None;
        let mut tick_count: usize = 0;

        if let Some(session) = &self.active_session {
            env_path = Some(session.cwd.to_string_lossy().into_owned());
            env_title = Some(
                self.workspaces
                    .workspaces
                    .iter()
                    .find(|w| w.path == session.cwd)
                    .map(|w| workspace_display_title(&self.workspaces, w))
                    .unwrap_or_else(|| {
                        session
                            .cwd
                            .file_name()
                            .and_then(|n| n.to_str())
                            .unwrap_or("workspace")
                            .to_string()
                    }),
            );
            tick_count = session
                .messages
                .iter()
                .filter(|m| matches!(m.role, Role::User | Role::Assistant))
                .count();
        }

        egui::ScrollArea::vertical()
            .auto_shrink(false)
            .stick_to_bottom(true)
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
                                for message in &session.messages {
                                    render_message_clean(ui, message);
                                    ui.add_space(18.0);
                                }
                            }
                            if self.is_streaming
                                || !self.live_text.is_empty()
                                || !self.live_reasoning.is_empty()
                            {
                                let mut blocks = Vec::new();
                                if !self.live_reasoning.is_empty() {
                                    blocks.push(MessageBlock::Reasoning(
                                        self.live_reasoning.clone(),
                                    ));
                                }
                                if !self.live_text.is_empty() {
                                    blocks.push(MessageBlock::Text(self.live_text.clone()));
                                } else if self.is_streaming {
                                    blocks.push(MessageBlock::Text("…".to_string()));
                                }
                                let live = ChatMessage {
                                    id: "streaming-assistant".to_string(),
                                    role: Role::Assistant,
                                    time_ms: now_ms(),
                                    turn: None,
                                    step: None,
                                    usage_tokens: None,
                                    blocks,
                                };
                                render_message_clean(ui, &live);
                                ui.add_space(16.0);
                            }
                            ui.add_space(14.0);
                        },
                    );
                });
            });

        // Боковые декоративно-навигационные элементы (показываем, только если не перекрывают текст)
        let side_space = (content_rect.width() - col_width) * 0.5;
        if side_space >= 44.0 && tick_count > 1 {
            let shown_ticks = tick_count.min(20);
            let step_y = 9.0;
            let total_h = (shown_ticks as f32 - 1.0) * step_y;
            let start_y = content_rect.center().y - total_h * 0.5;
            let x = content_rect.left() + 8.0;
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

        if side_space >= 270.0 {
            if let (Some(title), Some(path)) = (env_title, env_path) {
                let card_w = 248.0;
                let card_h = 62.0;
                let card_rect = Rect::from_min_size(
                    pos2(content_rect.right() - card_w - 6.0, content_rect.top() + 18.0),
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
                let env_label = format!("{title}  ·  {path}");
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

    fn settings_row(&self, ui: &mut egui::Ui, width: f32) {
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

        ui.allocate_ui_with_layout(
            vec2(width, 22.0),
            egui::Layout::left_to_right(egui::Align::Center),
            |ui| {
                ui.spacing_mut().item_spacing.x = 5.0;
                draw_icon(ui, Icon::Folder, 14.5, TEXT_DIM);
                let shown_ws = truncate_to_width(
                    ui.painter(),
                    &workspace_title,
                    FontId::proportional(13.0),
                    230.0,
                );
                ui.label(RichText::new(shown_ws).size(13.0).color(TEXT_DIM));
                draw_icon(ui, Icon::ChevronDown, 11.0, MUTED);

                ui.add_space(12.0);
                draw_icon(ui, Icon::Sliders, 14.5, TEXT_DIM);
                ui.label(RichText::new("Стандартный режим").size(13.0).color(TEXT_DIM));
                draw_icon(ui, Icon::ChevronDown, 11.0, MUTED);

                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = 14.0;
                    for label in ["Excel", "Word", "PPT"] {
                        draw_doc_chip(ui, label);
                    }
                });
            },
        );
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

        ui.allocate_ui_with_layout(
            vec2(width, 0.0),
            egui::Layout::top_down(egui::Align::Min),
            |ui| {
                egui::Frame::new()
                    .fill(COMPOSER)
                    .stroke(Stroke::new(1.0, COMPOSER_BORDER))
                    .corner_radius(16.0)
                    .inner_margin(egui::Margin::symmetric(16, 14))
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.add(
                            egui::TextEdit::multiline(&mut self.composer_text)
                                .frame(egui::Frame::NONE)
                                .hint_text(hint)
                                .font(FontId::proportional(BODY_SIZE))
                                .desired_rows(3)
                                .desired_width(f32::INFINITY),
                        );
                        ui.add_space(10.0);
                        ui.horizontal(|ui| {
                            let (plus_rect, plus_resp) =
                                ui.allocate_exact_size(vec2(30.0, 30.0), Sense::click());
                            ui.painter().rect_filled(
                                plus_rect,
                                15.0,
                                if plus_resp.hovered() {
                                    Color32::from_rgb(72, 75, 84)
                                } else {
                                    Color32::from_rgb(56, 58, 65)
                                },
                            );
                            paint_icon(
                                ui.painter(),
                                Rect::from_center_size(plus_rect.center(), vec2(13.5, 13.5)),
                                Icon::Plus,
                                TEXT,
                            );
                            ui.add_space(8.0);
                            draw_icon(ui, Icon::Shield, 14.0, TEXT_DIM);
                            ui.add_space(2.0);
                            ui.label(RichText::new(access_label).size(13.0).color(TEXT_DIM));
                            draw_icon(ui, Icon::ChevronDown, 11.5, MUTED);

                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                let can_send =
                                    !self.composer_text.trim().is_empty() && !self.is_streaming;
                                let (send_rect, send_resp) =
                                    ui.allocate_exact_size(vec2(32.0, 32.0), Sense::click());
                                let send_fill = if can_send {
                                    Color32::from_rgb(77, 107, 254)
                                } else {
                                    Color32::from_rgb(74, 88, 112)
                                };
                                ui.painter().rect_filled(send_rect, 16.0, send_fill);
                                paint_icon(
                                    ui.painter(),
                                    Rect::from_center_size(send_rect.center(), vec2(14.5, 14.5)),
                                    Icon::ArrowUp,
                                    if can_send {
                                        Color32::WHITE
                                    } else {
                                        Color32::from_rgb(192, 200, 214)
                                    },
                                );
                                if can_send && send_resp.clicked() {
                                    self.send_message();
                                }
                                ui.add_space(4.0);
                                let model = self
                                    .llm_config
                                    .as_ref()
                                    .map(model_display_name)
                                    .unwrap_or_else(|| "Модель не найдена".to_string());
                                draw_model_chip(ui, &model, in_chat && self.llm_config.is_some());
                            });
                        });
                    });
            },
        );
    }

    fn telemetry_bar(&self, ui: &mut egui::Ui, width: f32) {
        let Some(session) = &self.active_session else {
            return;
        };
        let mut parts = Vec::new();
        let turns = session.turns.max(session.last_turn);
        let steps = session.steps.max(session.messages.len() as u64);
        parts.push(format!("Ходы: {turns}, шагов {steps}"));
        if let Some(tok) = session.total_tokens {
            parts.push(format!("{} ток", format_compact_tokens(tok)));
        }
        if let Some(pct) = session.cache_hit_pct {
            parts.push(format!("Попаданий кэш {pct}%"));
        }
        let line = parts.join("  ·  ");
        let galley = ui.painter().layout_no_wrap(line.clone(), FontId::proportional(11.5), MUTED);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            ui.add_space(((width - galley.size().x) * 0.5).max(0.0));
            ui.label(RichText::new(line).size(11.5).color(MUTED));
        });
    }
}

impl eframe::App for DshApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        self.poll_chat(ui.ctx());
        egui::Panel::top("menu_bar")
            .exact_size(TOP_BAR_HEIGHT)
            .frame(
                egui::Frame::new()
                    .fill(SIDEBAR)
                    .inner_margin(egui::Margin::symmetric(4, 2)),
            )
            .show(ui, |ui| self.menu_bar(ui));
        if self.show_sidebar {
            egui::Panel::left("sidebar")
                .resizable(false)
                .exact_size(SIDEBAR_WIDTH)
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
                .frame(
                    egui::Frame::new()
                        .fill(BG)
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
                                self.composer(ui, width, true);
                                ui.add_space(6.0);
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
        semibold.extend(prop_fallback);
        fonts.families.insert(semibold_family(), semibold);
    } else {
        fonts.families.insert(semibold_family(), prop_fallback);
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
    let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), 38.0), Sense::click());
    let fill = if response.hovered() {
        NEW_SESSION_HOVER
    } else {
        NEW_SESSION_BG
    };
    ui.painter().rect_filled(rect, 8.0, fill);
    let galley = ui.painter().layout_no_wrap(
        "Новая сессия".to_string(),
        FontId::new(13.5, semibold_family()),
        TEXT,
    );
    let icon_size = 15.5;
    let total_w = icon_size + 8.0 + galley.size().x;
    let start_x = rect.center().x - total_w / 2.0;
    paint_icon(
        ui.painter(),
        Rect::from_center_size(
            pos2(start_x + icon_size / 2.0, rect.center().y),
            vec2(icon_size, icon_size),
        ),
        Icon::PlusCircle,
        TEXT,
    );
    ui.painter().galley(
        pos2(
            start_x + icon_size + 8.0,
            rect.center().y - galley.size().y / 2.0,
        ),
        galley,
        TEXT,
    );
    response.clicked()
}

fn workspace_header(ui: &mut egui::Ui, title: &str, accented: bool) -> bool {
    let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), 29.0), Sense::click());
    if response.hovered() {
        ui.painter().rect_filled(rect, 6.0, ROW_HOVER);
    }
    let text_color = if response.hovered() || accented {
        TEXT
    } else {
        TEXT_DIM
    };
    let icon_rect = Rect::from_center_size(pos2(rect.left() + 12.0, rect.center().y), vec2(15.5, 15.5));
    if accented {
        paint_icon(ui.painter(), icon_rect, Icon::FolderFilled, FOLDER_ACTIVE);
    } else {
        paint_icon(ui.painter(), icon_rect, Icon::Folder, MUTED);
    }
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
        ui.painter().rect_filled(rect, 6.0, ROW_HOVER);
    }
    paint_icon(
        ui.painter(),
        Rect::from_center_size(pos2(rect.left() + 12.0, rect.center().y), vec2(16.0, 16.0)),
        icon,
        TEXT_DIM,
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

fn model_display_name(config: &LlmConfig) -> String {
    let model = match config.model.as_str() {
        "deepseek-v4.1-flash-1214-uncensored" => "DeepSeek V4.1 Flash 1214".to_string(),
        other => other.to_string(),
    };
    match config.reasoning_effort.as_deref() {
        Some(effort) if !effort.is_empty() => format!("{model} {}", capitalize(effort)),
        _ => model,
    }
}

fn capitalize(text: &str) -> String {
    let mut chars = text.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().collect::<String>() + chars.as_str(),
        None => String::new(),
    }
}

fn preview_badge(ui: &mut egui::Ui) {
    egui::Frame::new()
        .fill(Color32::from_rgb(43, 45, 52))
        .corner_radius(6.0)
        .inner_margin(egui::Margin::symmetric(7, 1))
        .show(ui, |ui| {
            ui.label(
                RichText::new("предварительный просмотр")
                    .size(11.0)
                    .color(Color32::from_rgb(178, 182, 192)),
            );
        });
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
    let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), 29.0), Sense::click());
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

/// Рендер сообщений без тяжёлых рамок, с футером действий для ответов ассистента
fn render_message_clean(ui: &mut egui::Ui, message: &ChatMessage) {
    ui.push_id(&message.id, |ui| match message.role {
        Role::User => {
            egui::Frame::new()
                .fill(CARD_USER)
                .corner_radius(10.0)
                .inner_margin(egui::Margin::symmetric(14, 10))
                .show(ui, |ui| {
                    for block in &message.blocks {
                        if let MessageBlock::Text(text) = block {
                            let mut job = LayoutJob::default();
                            job.append(
                                &truncate(text, 12_000),
                                0.0,
                                TextFormat {
                                    font_id: FontId::proportional(BODY_SIZE),
                                    color: TEXT,
                                    line_height: Some(BODY_LINE_HEIGHT),
                                    underline: Stroke::NONE,
                                    ..Default::default()
                                },
                            );
                            ui.add(egui::Label::new(job).wrap());
                        }
                    }
                });
        }
        Role::Assistant | Role::System => {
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
                        egui::CollapsingHeader::new(
                            RichText::new(format!(
                                "Размышления · {} симв.",
                                text.chars().count()
                            ))
                            .size(12.5)
                            .color(MUTED),
                        )
                        .id_salt(("reasoning", block_index))
                        .default_open(false)
                        .show(ui, |ui| {
                            ui.add(
                                egui::Label::new(
                                    RichText::new(truncate(text, 8_000))
                                        .size(13.0)
                                        .color(MUTED),
                                )
                                .wrap(),
                            );
                        });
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
        ui.spacing_mut().item_spacing.x = 4.0;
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
            ui.label(
                RichText::new(format!("Использование {} ток", format_compact_tokens(tokens)))
                    .size(11.5)
                    .color(MUTED),
            );
            ui.add_space(4.0);
        }
        let ts = format_short_timestamp(message.time_ms);
        if !ts.is_empty() {
            ui.label(RichText::new(ts).size(11.5).color(MUTED));
        }
    });
}

/// Рендерер Markdown: заголовки, абзацы, вложенные/нумерованные списки с висячим отступом,
/// блоки кода, **жирный** и `инлайн-код`.
fn render_markdown(ui: &mut egui::Ui, text: &str) {
    let mut in_code_block = false;
    let mut code_lines: Vec<&str> = Vec::new();

    for raw_line in text.lines() {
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
                ui.add_space(6.0);
                code_lines.clear();
                in_code_block = false;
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
            ui.add_space(8.0);
            continue;
        }

        // Заголовки
        if let Some((level, heading)) = parse_heading(trimmed_start) {
            ui.add_space(4.0);
            let size = match level {
                1 => 18.0,
                2 => 16.0,
                _ => 15.0,
            };
            ui.add(
                egui::Label::new(
                    RichText::new(heading)
                        .font(FontId::new(size, semibold_family()))
                        .color(Color32::WHITE),
                )
                .wrap(),
            );
            ui.add_space(4.0);
            continue;
        }

        // Вложенные и обычные списки с корректным висячим отступом
        let leading_spaces = trimmed_end.len() - trimmed_start.len();
        let list_item = if let Some(rest) = trimmed_start
            .strip_prefix("- ")
            .or_else(|| trimmed_start.strip_prefix("* "))
            .or_else(|| trimmed_start.strip_prefix("• "))
        {
            let level = (leading_spaces / 2).min(3);
            Some((14.0 + level as f32 * 18.0, "•".to_string(), rest))
        } else {
            parse_numbered_item(trimmed_start).map(|(marker, rest)| {
                let level = (leading_spaces / 2).min(3);
                (14.0 + level as f32 * 18.0, marker, rest)
            })
        };

        if let Some((indent, marker, content)) = list_item {
            let mut job = LayoutJob::default();
            append_inline_markdown(&mut job, content, BODY_SIZE);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 0.0;
                ui.add_space(indent);
                ui.allocate_ui_with_layout(
                    vec2(18.0, 0.0),
                    egui::Layout::top_down(egui::Align::Min),
                    |ui| {
                        ui.label(
                            RichText::new(marker)
                                .font(FontId::proportional(BODY_SIZE))
                                .color(TEXT_DIM),
                        );
                    },
                );
                let text_w = ui.available_width().max(80.0);
                ui.allocate_ui_with_layout(
                    vec2(text_w, 0.0),
                    egui::Layout::top_down(egui::Align::Min),
                    |ui| {
                        ui.add(egui::Label::new(job).wrap());
                    },
                );
            });
            ui.add_space(5.0);
        } else {
            let mut job = LayoutJob::default();
            append_inline_markdown(&mut job, trimmed_end, BODY_SIZE);
            ui.add(egui::Label::new(job).wrap());
            ui.add_space(6.0);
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

fn append_inline_markdown(job: &mut LayoutJob, input: &str, size: f32) {
    let mut rest = input;
    while !rest.is_empty() {
        let next_code = rest.find('`');
        let next_bold = rest.find("**");

        match (next_code, next_bold) {
            (Some(c), b) if b.is_none() || c < b.unwrap() => {
                if c > 0 {
                    job.append(
                        &rest[..c],
                        0.0,
                        TextFormat {
                            font_id: FontId::proportional(size),
                            color: TEXT,
                            line_height: Some(BODY_LINE_HEIGHT),
                            underline: Stroke::NONE,
                            ..Default::default()
                        },
                    );
                }
                let after = &rest[c + 1..];
                if let Some(end) = after.find('`') {
                    let padded = format!("\u{2009}{}\u{2009}", &after[..end]);
                    job.append(
                        &padded,
                        0.0,
                        TextFormat {
                            font_id: FontId::monospace(size - 1.5),
                            color: Color32::from_rgb(226, 230, 238),
                            background: CODE_BG,
                            line_height: Some(BODY_LINE_HEIGHT),
                            underline: Stroke::NONE,
                            ..Default::default()
                        },
                    );
                    rest = &after[end + 1..];
                } else {
                    job.append(
                        &rest[c..],
                        0.0,
                        TextFormat {
                            font_id: FontId::proportional(size),
                            color: TEXT,
                            line_height: Some(BODY_LINE_HEIGHT),
                            underline: Stroke::NONE,
                            ..Default::default()
                        },
                    );
                    break;
                }
            }
            (_, Some(b)) => {
                if b > 0 {
                    job.append(
                        &rest[..b],
                        0.0,
                        TextFormat {
                            font_id: FontId::proportional(size),
                            color: TEXT,
                            line_height: Some(BODY_LINE_HEIGHT),
                            underline: Stroke::NONE,
                            ..Default::default()
                        },
                    );
                }
                let after = &rest[b + 2..];
                if let Some(end) = after.find("**") {
                    job.append(
                        &after[..end],
                        0.0,
                        TextFormat {
                            font_id: FontId::new(size, semibold_family()),
                            color: Color32::from_rgb(246, 247, 250),
                            line_height: Some(BODY_LINE_HEIGHT),
                            underline: Stroke::NONE,
                            ..Default::default()
                        },
                    );
                    rest = &after[end + 2..];
                } else {
                    job.append(
                        &rest[b..],
                        0.0,
                        TextFormat {
                            font_id: FontId::proportional(size),
                            color: TEXT,
                            line_height: Some(BODY_LINE_HEIGHT),
                            underline: Stroke::NONE,
                            ..Default::default()
                        },
                    );
                    break;
                }
            }
            _ => {
                job.append(
                    rest,
                    0.0,
                    TextFormat {
                        font_id: FontId::proportional(size),
                        color: TEXT,
                        line_height: Some(BODY_LINE_HEIGHT),
                        underline: Stroke::NONE,
                        ..Default::default()
                    },
                );
                break;
            }
        }
    }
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
    if tokens >= 1_000_000 {
        format!("{:.1}M", tokens as f64 / 1_000_000.0)
    } else if tokens >= 1_000 {
        format!("{}k", tokens / 1_000)
    } else {
        tokens.to_string()
    }
}

/// Форматирует epoch-мс в `M/D HH:MM` (UTC, без внешних зависимостей вроде `chrono`).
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
        format!("{}m", diff_sec / 60)
    } else if diff_sec < 86_400 {
        format!("{}h", diff_sec / 3600)
    } else if diff_sec < 86_400 * 30 {
        format!("{}d", diff_sec / 86_400)
    } else {
        format!("{}mo", diff_sec / (86_400 * 30))
    }
}
