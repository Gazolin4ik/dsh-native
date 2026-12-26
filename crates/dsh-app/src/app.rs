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

// Палитра, максимально приближенная к оригинальному Electron/Web DSH
const BG: Color32 = Color32::from_rgb(20, 20, 21);
const SIDEBAR: Color32 = Color32::from_rgb(24, 24, 26);
const BORDER: Color32 = Color32::from_rgb(38, 38, 42);
const COMPOSER: Color32 = Color32::from_rgb(34, 35, 39);
const COMPOSER_BORDER: Color32 = Color32::from_rgb(56, 58, 66);
const CODE_BG: Color32 = Color32::from_rgb(40, 42, 48);
const CARD_USER: Color32 = Color32::from_rgb(34, 36, 42);
const ACCENT: Color32 = Color32::from_rgb(92, 124, 178);
const MUTED: Color32 = Color32::from_rgb(142, 146, 156);
const TEXT: Color32 = Color32::from_rgb(232, 234, 238);
const TEXT_DIM: Color32 = Color32::from_rgb(196, 200, 208);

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
    Folder,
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
}

fn paint_icon(painter: &egui::Painter, rect: Rect, icon: Icon, color: Color32) {
    let c = rect.center();
    let s = rect.width().min(rect.height()) * 0.5;
    let stroke = Stroke::new(1.3, color);
    let thin = Stroke::new(1.15, color);

    match icon {
        Icon::Grid => {
            let gap = s * 0.16;
            let box_s = s * 0.62;
            for dx in [-1.0, 1.0] {
                for dy in [-1.0, 1.0] {
                    let min = pos2(
                        c.x + if dx < 0.0 { -gap - box_s } else { gap },
                        c.y + if dy < 0.0 { -gap - box_s } else { gap },
                    );
                    painter.rect_stroke(
                        Rect::from_min_size(min, vec2(box_s, box_s)),
                        1.8,
                        thin,
                        StrokeKind::Inside,
                    );
                }
            }
        }
        Icon::Sparkle => {
            let r_out = s * 0.85;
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
            painter.line_segment([c, pos2(c.x, c.y - s * 0.45)], thin);
            painter.line_segment([c, pos2(c.x + s * 0.34, c.y + s * 0.18)], thin);
        }
        Icon::MoreGrid => {
            let r = 1.2;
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
            painter.circle_stroke(center, r, thin);
            painter.line_segment(
                [
                    pos2(center.x + r * 0.7, center.y + r * 0.7),
                    pos2(c.x + s * 0.75, c.y + s * 0.75),
                ],
                stroke,
            );
        }
        Icon::Sort => {
            for (i, w) in [0.75, 0.52, 0.3].iter().enumerate() {
                let y = c.y + (i as f32 - 1.0) * s * 0.42;
                painter.line_segment(
                    [pos2(c.x - s * 0.75, y), pos2(c.x - s * 0.75 + s * 1.5 * w, y)],
                    thin,
                );
            }
        }
        Icon::Plus => {
            let r = s * 0.65;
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
                pos2(c.x - s * 0.15, top),
                pos2(c.x + s * 0.05, top + s * 0.24),
                pos2(right, top + s * 0.24),
                pos2(right, bottom),
                pos2(left, bottom),
            ];
            painter.add(egui::Shape::closed_line(pts, thin));
        }
        Icon::ChevronDown => {
            let w = s * 0.45;
            let h = s * 0.25;
            painter.line_segment([pos2(c.x - w, c.y - h), pos2(c.x, c.y + h)], thin);
            painter.line_segment([pos2(c.x, c.y + h), pos2(c.x + w, c.y - h)], thin);
        }
        Icon::Sliders => {
            for (i, knob_x) in [-0.25_f32, 0.3].iter().enumerate() {
                let y = c.y + if i == 0 { -s * 0.32 } else { s * 0.32 };
                painter.line_segment([pos2(c.x - s * 0.75, y), pos2(c.x + s * 0.75, y)], thin);
                painter.circle_filled(pos2(c.x + s * knob_x, y), 2.1, color);
            }
        }
        Icon::Doc => {
            let r = Rect::from_center_size(c, vec2(s * 1.25, s * 1.55));
            painter.rect_stroke(r, 1.8, thin, StrokeKind::Inside);
            painter.line_segment(
                [
                    pos2(r.left() + 2.5, c.y - s * 0.2),
                    pos2(r.right() - 2.5, c.y - s * 0.2),
                ],
                thin,
            );
            painter.line_segment(
                [
                    pos2(r.left() + 2.5, c.y + s * 0.22),
                    pos2(r.right() - 4.0, c.y + s * 0.22),
                ],
                thin,
            );
        }
        Icon::Settings => {
            painter.circle_stroke(c, s * 0.36, thin);
            for i in 0..8 {
                let a = (i as f32) * std::f32::consts::FRAC_PI_4;
                let dir = vec2(a.cos(), a.sin());
                painter.line_segment([c + dir * (s * 0.52), c + dir * (s * 0.82)], stroke);
            }
        }
        Icon::SidebarPanel => {
            let r = Rect::from_center_size(c, vec2(s * 1.65, s * 1.35));
            painter.rect_stroke(r, 2.2, thin, StrokeKind::Inside);
            let split_x = r.left() + r.width() * 0.36;
            painter.line_segment([pos2(split_x, r.top()), pos2(split_x, r.bottom())], thin);
        }
        Icon::CollapseLeft => {
            let w = s * 0.35;
            let h = s * 0.45;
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
            // Стилизованный «кит/пузырь» ближе к оригиналу
            let r = s * 0.72;
            let rect = Rect::from_center_size(c, vec2(r * 2.1, r * 1.45));
            painter.rect_stroke(rect, r * 0.7, Stroke::new(1.7, color), StrokeKind::Inside);
            painter.circle_filled(pos2(c.x + r * 0.42, c.y - r * 0.08), 1.6, color);
            painter.line_segment(
                [pos2(rect.left() - r * 0.3, c.y - r * 0.25), pos2(rect.left(), c.y)],
                Stroke::new(1.6, color),
            );
            painter.line_segment(
                [pos2(rect.left() - r * 0.3, c.y + r * 0.25), pos2(rect.left(), c.y)],
                Stroke::new(1.6, color),
            );
        }
        Icon::ArrowUp => {
            let h = s * 0.58;
            let w = s * 0.44;
            let st = Stroke::new(1.75, color);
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
            let r = Rect::from_center_size(c, vec2(s * 1.1, s * 1.1));
            painter.rect_stroke(r, 1.0, thin, StrokeKind::Inside);
        }
        Icon::Minimize => {
            let r = s * 0.55;
            painter.line_segment([pos2(c.x - r, c.y), pos2(c.x + r, c.y)], thin);
        }
        Icon::Shield => {
            let pts = vec![
                pos2(c.x, c.y - s * 0.78),
                pos2(c.x + s * 0.65, c.y - s * 0.48),
                pos2(c.x + s * 0.52, c.y + s * 0.35),
                pos2(c.x, c.y + s * 0.78),
                pos2(c.x - s * 0.52, c.y + s * 0.35),
                pos2(c.x - s * 0.65, c.y - s * 0.48),
            ];
            painter.add(egui::Shape::closed_line(pts, thin));
        }
        Icon::MenuLines => {
            for dy in [-0.42, 0.0, 0.42] {
                painter.line_segment(
                    [
                        pos2(c.x - s * 0.55, c.y + s * dy),
                        pos2(c.x + s * 0.55, c.y + s * dy),
                    ],
                    thin,
                );
            }
        }
        Icon::MoreDots => {
            for dx in [-0.55, 0.0, 0.55] {
                painter.circle_filled(pos2(c.x + s * dx, c.y), 1.3, color);
            }
        }
    }
}

fn draw_icon(ui: &mut egui::Ui, icon: Icon, size: f32, color: Color32) {
    let (rect, _) = ui.allocate_exact_size(vec2(size, size), Sense::hover());
    paint_icon(ui.painter(), rect, icon, color);
}

fn icon_button(ui: &mut egui::Ui, icon: Icon, size: f32, color: Color32) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(vec2(size + 8.0, size + 8.0), Sense::click());
    let draw_color = if response.hovered() { TEXT } else { color };
    paint_icon(
        ui.painter(),
        Rect::from_center_size(rect.center(), vec2(size, size)),
        icon,
        draw_color,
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
                if let Some(summary) = self.sessions.iter_mut().find(|summary| summary.id == id) {
                    summary.title = title;
                    summary.updated_at_ms = updated_at;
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
            pos2((rect.max.x - 140.0).max(rect.min.x), rect.max.y),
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
            ui.add_space(2.0);
            if icon_button(ui, Icon::SidebarPanel, 14.0, MUTED).clicked() {
                self.show_sidebar = !self.show_sidebar;
            }
            ui.add_space(6.0);
            ui.add(
                egui::Button::new(RichText::new("Приложение").size(12.5).color(TEXT_DIM))
                    .frame(false),
            );
            ui.add(
                egui::Button::new(RichText::new("Правка").size(12.5).color(TEXT_DIM))
                    .frame(false),
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if icon_button(ui, Icon::Close, 12.0, MUTED).clicked() {
                    ui.send_viewport_cmd(ViewportCommand::Close);
                }
                if icon_button(ui, Icon::Maximize, 12.0, MUTED).clicked() {
                    let maximized = ui.input(|i| i.viewport().maximized.unwrap_or(false));
                    ui.send_viewport_cmd(ViewportCommand::Maximized(!maximized));
                }
                if icon_button(ui, Icon::Minimize, 12.0, MUTED).clicked() {
                    ui.send_viewport_cmd(ViewportCommand::Minimized(true));
                }
            });
        });
    }

    fn sidebar(&mut self, ui: &mut egui::Ui) {
        if new_session_button(ui) {
            self.new_session();
        }
        ui.add_space(10.0);
        nav_item(ui, Icon::Grid, "Workbenches", Some("Sessions"));
        nav_item(ui, Icon::Sparkle, "Плагины", None);
        nav_item(ui, Icon::Clock, "Задачи автоматизации", None);
        nav_item(ui, Icon::MoreGrid, "Ещё", None);
        ui.add_space(12.0);
        ui.horizontal(|ui| {
            ui.label(RichText::new("Рабочие пространства").size(11.5).color(MUTED));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 2.0;
                let _ = icon_button(ui, Icon::Plus, 12.0, MUTED);
                let _ = icon_button(ui, Icon::Sort, 12.0, MUTED);
                let search_color = if self.search_open { ACCENT } else { MUTED };
                if icon_button(ui, Icon::Search, 12.0, search_color).clicked() {
                    self.search_open = !self.search_open;
                }
            });
        });
        ui.add_space(4.0);
        if self.search_open {
            ui.add(
                egui::TextEdit::singleline(&mut self.search)
                    .hint_text("Поиск по названию или пути…")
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
        let scroll_height = (ui.available_height() - 34.0).max(120.0);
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
                    let title = workspace_display_title(&self.workspaces, workspace);
                    if workspace_header(ui, &title) {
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
                            vec2(ui.available_width(), 22.0),
                            Sense::click(),
                        );
                        let more_color = if more_resp.hovered() { TEXT } else { MUTED };
                        let galley = ui.painter().layout_no_wrap(
                            format!("Показать больше сеансов {}", items.len() - limit),
                            FontId::proportional(11.5),
                            more_color,
                        );
                        ui.painter().galley(
                            pos2(
                                more_rect.left() + 24.0,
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
                        .size(12.0)
                        .color(MUTED),
                    );
                }
            });
        if let Some(summary) = chosen {
            self.select_session(summary);
        }
        ui.with_layout(egui::Layout::bottom_up(egui::Align::Min), |ui| {
            ui.horizontal(|ui| {
                draw_icon(ui, Icon::Settings, 14.0, MUTED);
                ui.label(RichText::new("Настройки").size(12.5).color(MUTED));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = 2.0;
                    if icon_button(ui, Icon::CollapseLeft, 13.0, MUTED).clicked() {
                        self.show_sidebar = false;
                    }
                    if icon_button(ui, Icon::SidebarPanel, 14.0, MUTED).clicked() {
                        self.show_sidebar = !self.show_sidebar;
                    }
                });
            });
        });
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
                pos2(rect.max.x - 28.0, rect.min.y),
                vec2(24.0, 24.0),
            );
            let split_resp = ui
                .interact(
                    split_rect,
                    egui::Id::unique("top_right_panel_toggle"),
                    Sense::click(),
                )
                .on_hover_text("Показать / скрыть боковую панель");
            paint_icon(
                ui.painter(),
                Rect::from_center_size(split_rect.center(), vec2(15.0, 15.0)),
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
        let top = ((ui.available_height() - 220.0) / 2.0).max(24.0);
        ui.add_space(top);
        ui.horizontal(|ui| {
            ui.add_space(((ui.available_width() - 360.0) / 2.0).max(0.0));
            draw_icon(ui, Icon::HeroBubble, 24.0, TEXT);
            ui.add_space(4.0);
            ui.label(
                RichText::new("В неизвестность")
                    .font(FontId::new(22.0, semibold_family()))
                    .color(TEXT),
            );
            ui.add_space(6.0);
            preview_badge(ui);
        });
        ui.add_space(22.0);
        let content_width = ui.available_width().min(720.0);
        ui.horizontal(|ui| {
            ui.add_space(((ui.available_width() - content_width) / 2.0).max(0.0));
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

        // Компактная шапка, как на 2-м скрине (оригинал)
        ui.horizontal(|ui| {
            ui.label(
                RichText::new(truncate_title(&session.title, 36))
                    .font(FontId::new(13.5, semibold_family()))
                    .color(TEXT),
            );
            ui.add_space(10.0);
            draw_icon(ui, Icon::Sliders, 12.0, MUTED);
            ui.label(RichText::new("Стандартный режим").size(12.0).color(MUTED));

            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                if icon_button(ui, Icon::SidebarPanel, 14.0, MUTED).clicked() {
                    self.show_sidebar = !self.show_sidebar;
                }
                let _ = icon_button(ui, Icon::MoreDots, 14.0, MUTED);
                let _ = icon_button(ui, Icon::MenuLines, 14.0, MUTED);
            });
        });

        ui.add_space(6.0);
        // Вкладки: Чат / Траектория / ...
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 18.0;
            let chat_resp = ui.label(
                RichText::new("Чат")
                    .font(FontId::new(12.5, semibold_family()))
                    .color(Color32::from_rgb(108, 152, 232)),
            );
            let y = chat_resp.rect.bottom() + 4.0;
            ui.painter().line_segment(
                [
                    pos2(chat_resp.rect.left(), y),
                    pos2(chat_resp.rect.right(), y),
                ],
                Stroke::new(2.0, Color32::from_rgb(108, 152, 232)),
            );
            ui.label(RichText::new("Траектория").size(12.5).color(MUTED));
            ui.label(RichText::new("...").size(12.5).color(MUTED));
        });

        ui.add_space(4.0);
        let sep_y = ui.cursor().min.y;
        ui.painter().line_segment(
            [pos2(ui.max_rect().left(), sep_y), pos2(ui.max_rect().right(), sep_y)],
            Stroke::new(1.0, BORDER),
        );
        ui.add_space(8.0);

        let col_width = ui.available_width().min(740.0);
        egui::ScrollArea::vertical()
            .auto_shrink(false)
            .stick_to_bottom(true)
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.add_space(((ui.available_width() - col_width) / 2.0).max(0.0));
                    ui.allocate_ui_with_layout(
                        vec2(col_width, 0.0),
                        egui::Layout::top_down(egui::Align::Min),
                        |ui| {
                            ui.set_width(col_width);
                            for message in &session.messages {
                                render_message_clean(ui, message);
                                ui.add_space(14.0);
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
                                    blocks,
                                };
                                render_message_clean(ui, &live);
                                ui.add_space(14.0);
                            }
                            ui.add_space(12.0);
                        },
                    );
                });
            });
    }

    fn settings_row(&self, ui: &mut egui::Ui, width: f32) {
        ui.set_width(width);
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
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 5.0;
            draw_icon(ui, Icon::Folder, 13.0, MUTED);
            ui.label(
                RichText::new(truncate_title(&workspace_title, 28))
                    .size(12.5)
                    .color(TEXT_DIM),
            );
            draw_icon(ui, Icon::ChevronDown, 11.0, MUTED);
            ui.add_space(12.0);
            draw_icon(ui, Icon::Sliders, 13.0, MUTED);
            ui.label(RichText::new("Стандартный режим").size(12.5).color(TEXT_DIM));
            draw_icon(ui, Icon::ChevronDown, 11.0, MUTED);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 12.0;
                for label in ["Excel", "Word", "PPT"] {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 4.0;
                        draw_icon(ui, Icon::Doc, 12.5, MUTED);
                        ui.label(RichText::new(label).size(12.0).color(MUTED));
                    });
                }
            });
        });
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
                    .inner_margin(egui::Margin::symmetric(14, 10))
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.add(
                            egui::TextEdit::multiline(&mut self.composer_text)
                                .frame(egui::Frame::NONE)
                                .hint_text(hint)
                                .desired_rows(2)
                                .desired_width(f32::INFINITY),
                        );
                        ui.add_space(6.0);
                        ui.horizontal(|ui| {
                            let (plus_rect, plus_resp) =
                                ui.allocate_exact_size(vec2(26.0, 26.0), Sense::click());
                            ui.painter().rect_filled(
                                plus_rect,
                                13.0,
                                if plus_resp.hovered() {
                                    Color32::from_rgb(56, 58, 66)
                                } else {
                                    Color32::from_rgb(46, 48, 55)
                                },
                            );
                            paint_icon(
                                ui.painter(),
                                Rect::from_center_size(plus_rect.center(), vec2(12.0, 12.0)),
                                Icon::Plus,
                                TEXT_DIM,
                            );
                            ui.add_space(6.0);
                            draw_icon(ui, Icon::Shield, 12.5, MUTED);
                            ui.label(RichText::new(access_label).size(12.0).color(MUTED));
                            draw_icon(ui, Icon::ChevronDown, 10.5, MUTED);
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                let can_send =
                                    !self.composer_text.trim().is_empty() && !self.is_streaming;
                                let (send_rect, send_resp) =
                                    ui.allocate_exact_size(vec2(30.0, 30.0), Sense::click());
                                let send_fill = if can_send {
                                    Color32::from_rgb(77, 107, 254)
                                } else {
                                    Color32::from_rgb(66, 78, 100)
                                };
                                ui.painter().rect_filled(send_rect, 15.0, send_fill);
                                paint_icon(
                                    ui.painter(),
                                    Rect::from_center_size(send_rect.center(), vec2(13.0, 13.0)),
                                    Icon::ArrowUp,
                                    if can_send {
                                        Color32::WHITE
                                    } else {
                                        Color32::from_rgb(175, 184, 200)
                                    },
                                );
                                if can_send && send_resp.clicked() {
                                    self.send_message();
                                }
                                ui.add_space(6.0);
                                draw_icon(ui, Icon::ChevronDown, 10.5, MUTED);
                                let model = self
                                    .llm_config
                                    .as_ref()
                                    .map(model_display_name)
                                    .unwrap_or_else(|| "Модель не найдена".to_string());
                                ui.label(RichText::new(model).size(12.0).color(MUTED));
                            });
                        });
                    });
            },
        );
    }
}

impl eframe::App for DshApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        self.poll_chat(ui.ctx());
        egui::Panel::top("menu_bar")
            .exact_size(34.0)
            .frame(
                egui::Frame::new()
                    .fill(BG)
                    .inner_margin(egui::Margin::symmetric(10, 4)),
            )
            .show(ui, |ui| self.menu_bar(ui));
        if self.show_sidebar {
            egui::Panel::left("sidebar")
                .resizable(false)
                .exact_size(280.0)
                .frame(
                    egui::Frame::new()
                        .fill(SIDEBAR)
                        .stroke(Stroke::new(1.0, BORDER))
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
                    ui.horizontal(|ui| {
                        let width = ui.available_width().min(720.0);
                        ui.add_space(((ui.available_width() - width) / 2.0).max(0.0));
                        ui.allocate_ui_with_layout(
                            vec2(width, 0.0),
                            egui::Layout::top_down(egui::Align::Min),
                            |ui| self.composer(ui, width, true),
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

    // ИСПРАВЛЕНО: сначала добавляем обычный шрифт на индекс 0,
    // а жирный кладём в отдельное семейство `semibold`, иначе весь UI был жирным.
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

    if let Ok(bytes) = std::fs::read(r"C:\Windows\Fonts\segoeuib.ttf") {
        fonts.font_data.insert(
            "segoe_bold".to_string(),
            std::sync::Arc::new(FontData::from_owned(bytes)),
        );
        fonts
            .families
            .insert(semibold_family(), vec!["segoe_bold".to_string()]);
    } else {
        let fallback = fonts
            .families
            .get(&FontFamily::Proportional)
            .cloned()
            .unwrap_or_default();
        fonts.families.insert(semibold_family(), fallback);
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
            .insert(TextStyle::Body, FontId::proportional(13.5));
        style
            .text_styles
            .insert(TextStyle::Button, FontId::proportional(13.0));
    });
}

fn new_session_button(ui: &mut egui::Ui) -> bool {
    let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), 32.0), Sense::click());
    let fill = if response.hovered() {
        Color32::from_rgb(46, 48, 55)
    } else {
        Color32::from_rgb(38, 39, 44)
    };
    ui.painter().rect(
        rect,
        7.0,
        fill,
        Stroke::new(1.0, Color32::from_rgb(64, 67, 76)),
        StrokeKind::Inside,
    );
    let galley = ui.painter().layout_no_wrap(
        "Новая сессия".to_string(),
        FontId::proportional(13.0),
        TEXT,
    );
    let icon_size = 12.0;
    let total_w = icon_size + 7.0 + galley.size().x;
    let start_x = rect.center().x - total_w / 2.0;
    paint_icon(
        ui.painter(),
        Rect::from_center_size(
            pos2(start_x + icon_size / 2.0, rect.center().y),
            vec2(icon_size, icon_size),
        ),
        Icon::Plus,
        TEXT,
    );
    ui.painter().galley(
        pos2(
            start_x + icon_size + 7.0,
            rect.center().y - galley.size().y / 2.0,
        ),
        galley,
        TEXT,
    );
    response.clicked()
}

fn workspace_header(ui: &mut egui::Ui, title: &str) -> bool {
    let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), 25.0), Sense::click());
    if response.hovered() {
        ui.painter()
            .rect_filled(rect, 5.0, Color32::from_rgb(31, 32, 37));
    }
    let color = if response.hovered() {
        TEXT
    } else {
        Color32::from_rgb(208, 211, 218)
    };
    paint_icon(
        ui.painter(),
        Rect::from_center_size(pos2(rect.left() + 10.0, rect.center().y), vec2(13.0, 13.0)),
        Icon::Folder,
        MUTED,
    );
    let galley = ui.painter().layout_no_wrap(
        truncate_title(title, 26),
        FontId::proportional(12.5),
        color,
    );
    ui.painter().galley(
        pos2(rect.left() + 23.0, rect.center().y - galley.size().y / 2.0),
        galley,
        color,
    );
    response.clicked()
}

fn nav_item(ui: &mut egui::Ui, icon: Icon, label: &str, badge: Option<&str>) {
    let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), 26.0), Sense::click());
    if response.hovered() {
        ui.painter()
            .rect_filled(rect, 5.0, Color32::from_rgb(31, 32, 37));
    }
    paint_icon(
        ui.painter(),
        Rect::from_center_size(pos2(rect.left() + 10.0, rect.center().y), vec2(13.5, 13.5)),
        icon,
        MUTED,
    );
    let galley =
        ui.painter()
            .layout_no_wrap(label.to_string(), FontId::proportional(12.5), TEXT_DIM);
    ui.painter().galley(
        pos2(rect.left() + 24.0, rect.center().y - galley.size().y / 2.0),
        galley,
        TEXT_DIM,
    );
    if let Some(badge) = badge {
        let badge_galley =
            ui.painter()
                .layout_no_wrap(badge.to_string(), FontId::proportional(11.5), MUTED);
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
        .fill(Color32::from_rgb(38, 40, 48))
        .corner_radius(9.0)
        .inner_margin(egui::Margin::symmetric(8, 2))
        .show(ui, |ui| {
            ui.label(
                RichText::new("Предварительный просмотр")
                    .size(11.0)
                    .color(MUTED),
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
    let title = truncate_title(&summary.title, 32);
    let age = format_short_age(summary.updated_at_ms);
    let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), 24.0), Sense::click());
    if selected {
        ui.painter()
            .rect_filled(rect, 5.0, Color32::from_rgb(38, 40, 46));
    } else if response.hovered() {
        ui.painter()
            .rect_filled(rect, 5.0, Color32::from_rgb(30, 31, 36));
    }
    let color = if selected {
        TEXT
    } else {
        Color32::from_rgb(185, 189, 198)
    };
    let title_galley =
        ui.painter()
            .layout_no_wrap(title, FontId::proportional(12.0), color);
    ui.painter().galley(
        pos2(rect.left() + 24.0, rect.center().y - title_galley.size().y / 2.0),
        title_galley,
        color,
    );
    let age_galley =
        ui.painter()
            .layout_no_wrap(age, FontId::proportional(10.5), MUTED);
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

fn truncate_title(text: &str, max_chars: usize) -> String {
    let count = text.chars().count();
    if count <= max_chars {
        return text.to_string();
    }
    let mut out: String = text.chars().take(max_chars.saturating_sub(1)).collect();
    out.push('…');
    out
}

/// Рендер сообщений без тяжёлых рамок, как в оригинальном DSH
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
                            ui.add(
                                egui::Label::new(
                                    RichText::new(truncate(text, 12_000))
                                        .size(13.5)
                                        .color(TEXT),
                                )
                                .wrap(),
                            );
                        }
                    }
                });
        }
        Role::Assistant | Role::System => {
            for (block_index, block) in message.blocks.iter().enumerate() {
                match block {
                    MessageBlock::Text(text) => {
                        render_markdown(ui, &truncate(text, 12_000));
                    }
                    MessageBlock::Reasoning(text) => {
                        egui::CollapsingHeader::new(
                            RichText::new(format!(
                                "Размышления · {} симв.",
                                text.chars().count()
                            ))
                            .size(12.0)
                            .color(MUTED),
                        )
                        .id_salt(("reasoning", block_index))
                        .default_open(false)
                        .show(ui, |ui| {
                            ui.add(
                                egui::Label::new(
                                    RichText::new(truncate(text, 8_000))
                                        .size(12.5)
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
                                .size(12.0)
                                .color(MUTED),
                        )
                        .id_salt(("tool-call", block_index))
                        .default_open(false)
                        .show(ui, |ui| {
                            ui.add(
                                egui::Label::new(
                                    RichText::new(truncate(arguments, 6_000))
                                        .monospace()
                                        .size(12.0)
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
                            .size(12.0)
                            .color(MUTED),
                        )
                        .id_salt(("tool-result", block_index))
                        .default_open(false)
                        .show(ui, |ui| {
                            ui.add(
                                egui::Label::new(
                                    RichText::new(truncate(text, 8_000))
                                        .monospace()
                                        .size(12.0)
                                        .color(TEXT_DIM),
                                )
                                .wrap(),
                            );
                        });
                    }
                }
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
                            .size(12.0)
                            .color(MUTED),
                    )
                    .id_salt(("tool-only", block_index))
                    .default_open(false)
                    .show(ui, |ui| {
                        ui.add(
                            egui::Label::new(
                                RichText::new(truncate(text, 8_000))
                                    .monospace()
                                    .size(12.0)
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

/// Простой рендерер Markdown: абзацы, списки (- / *), **жирный**, `инлайн-код`.
fn render_markdown(ui: &mut egui::Ui, text: &str) {
    for raw_line in text.lines() {
        let trimmed = raw_line.trim_end();
        if trimmed.trim().is_empty() {
            ui.add_space(6.0);
            continue;
        }
        let (indent, bullet, content) = if let Some(rest) = trimmed.strip_prefix("- ") {
            (14.0, true, rest)
        } else if let Some(rest) = trimmed.strip_prefix("* ") {
            (14.0, true, rest)
        } else {
            (0.0, false, trimmed)
        };

        let mut job = LayoutJob::default();
        if bullet {
            job.append(
                "•  ",
                indent,
                TextFormat {
                    font_id: FontId::proportional(13.5),
                    color: MUTED,
                    ..Default::default()
                },
            );
        }
        append_inline_markdown(&mut job, content, 13.5);
        ui.add(egui::Label::new(job).wrap());
        ui.add_space(2.0);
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
                            ..Default::default()
                        },
                    );
                }
                let after = &rest[c + 1..];
                if let Some(end) = after.find('`') {
                    job.append(
                        &after[..end],
                        0.0,
                        TextFormat {
                            font_id: FontId::monospace(size - 1.0),
                            color: Color32::from_rgb(220, 224, 232),
                            background: CODE_BG,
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
                            color: Color32::WHITE,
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
                            ..Default::default()
                        },
                    );
                    break;
                }
            }
            (None, None) => {
                job.append(
                    rest,
                    0.0,
                    TextFormat {
                        font_id: FontId::proportional(size),
                        color: TEXT,
                        ..Default::default()
                    },
                );
                break;
            }
            _ => {
                job.append(
                    rest,
                    0.0,
                    TextFormat {
                        font_id: FontId::proportional(size),
                        color: TEXT,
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
