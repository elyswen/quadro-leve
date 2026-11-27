use crate::{core::*, win::*};
use eframe::egui::{self as e, Color32 as C, RichText as R, Stroke, Vec2};
use std::{
    collections::VecDeque, fs::File, path::PathBuf, process::Child, sync::mpsc, time::Duration,
};

const BG: C = C::from_rgb(13, 17, 22);
const SIDE: C = C::from_rgb(17, 23, 29);
const PANEL: C = C::from_rgb(25, 33, 41);
const LINE: C = C::from_rgb(46, 58, 70);
const TEXT: C = C::from_rgb(240, 248, 255);
const MUTED: C = C::from_rgb(155, 172, 188);
const ACC: C = C::from_rgb(115, 232, 195);
const GOLD: C = C::from_rgb(247, 194, 110);
const BLUE: C = C::from_rgb(119, 171, 255);
const TABS: [(&str, &str); 7] = [
    ("01", "Visão geral"),
    ("02", "Perfis de jogo"),
    ("03", "Medição FPS"),
    ("04", "Gráficos do jogo"),
    ("05", "Windows"),
    ("06", "Armazenamento"),
    ("07", "Histórico"),
];
pub fn run() -> eframe::Result {
    let opts = eframe::NativeOptions {
        viewport: e::ViewportBuilder::default()
            .with_inner_size([1100.0, 760.0])
            .with_icon(e::IconData {
                rgba: include_bytes!("../assets/quadro-leve.rgba").to_vec(),
                width: 64,
                height: 64,
            })
            .with_min_inner_size([830., 620.]),
        ..Default::default()
    };
    eframe::run_native(
        "Quadro Leve",
        opts,
        Box::new(|cc| Ok(Box::new(App::new(cc)))),
    )
}
enum Job {
    Inv(Res<String>),
    Scan(Res<Storage>),
    Bench(usize, Res<Benchmark>),
}
struct App {
    dir: Option<PathBuf>,
    _lock: Option<File>,
    screen: usize,
    status: String,
    rx: mpsc::Receiver<Tick>,
    samples: VecDeque<Sample>,
    key: bool,
    tx_job: mpsc::Sender<Job>,
    rx_job: mpsc::Receiver<Job>,
    busy: bool,
    profiles: Vec<Profile>,
    selected: usize,
    editing: Profile,
    plans: Vec<(String, String)>,
    child: Option<Child>,
    profile_confirm: bool,
    background_review: bool,
    captures: [String; 2],
    bench: [Option<Benchmark>; 2],
    exe_filter: String,
    ini: String,
    quality: u8,
    scale: u8,
    cap: u16,
    preview: Option<GraphicsUndo>,
    graphics_confirm: bool,
    inv_mode: usize,
    inv: String,
    filter: String,
    storage_path: String,
    storage: Option<Storage>,
}
fn card(ui: &mut e::Ui, f: impl FnOnce(&mut e::Ui)) {
    e::Frame::new()
        .fill(PANEL)
        .stroke(Stroke::new(1_f32, LINE))
        .corner_radius(10)
        .inner_margin(15.)
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            f(ui);
        });
}
fn title(ui: &mut e::Ui, sub: &str, t: &str, d: &str) {
    ui.label(R::new(sub.to_uppercase()).color(ACC).strong().size(11.));
    ui.add_space(3.);
    ui.label(R::new(t).size(30.).strong().color(TEXT));
    ui.label(R::new(d).color(MUTED).size(14.));
    ui.add_space(14.);
}
fn primary(ui: &mut e::Ui, t: &str, on: bool) -> bool {
    ui.add_enabled(
        on,
        e::Button::new(R::new(t).strong().color(if on { BG } else { MUTED }))
            .fill(if on { ACC } else { LINE })
            .min_size(Vec2::new(80., 30.)),
    )
    .clicked()
}
fn metric(ui: &mut e::Ui, t: &str, v: Option<f64>, label: &str) {
    card(ui, |ui| {
        ui.label(R::new(t).color(MUTED).strong().size(12.));
        ui.label(
            R::new(v.map_or_else(|| "—".into(), |v| format!("{v:.0}%")))
                .color(TEXT)
                .size(26.)
                .strong(),
        );
        ui.label(R::new(label).color(MUTED).size(11.));
    });
}
fn graph(ui: &mut e::Ui, series: &[(Vec<Option<f64>>, C)], ceiling: f64, h: f32) {
    let (r, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), h), e::Sense::hover());
    let p = ui.painter_at(r);
    p.rect_filled(r, 6, BG);
    let r = r.shrink(8.0);
    for v in 0..=4 {
        let y = r.bottom() - r.height() * v as f32 / 4.;
        p.line_segment(
            [e::pos2(r.left(), y), e::pos2(r.right(), y)],
            Stroke::new(1_f32, LINE),
        );
    }
    for (s, c) in series {
        let mut before = None;
        for (i, n) in s.iter().enumerate() {
            let next = n.map(|x| {
                e::pos2(
                    r.left() + r.width() * i as f32 / s.len().saturating_sub(1).max(1) as f32,
                    r.bottom() - r.height() * (x / ceiling).clamp(0., 1.) as f32,
                )
            });
            if let (Some(a), Some(b)) = (before, next) {
                p.line_segment([a, b], Stroke::new(2_f32, *c));
            }
            before = next;
        }
    }
}
fn label_path(ui: &mut e::Ui, label: &str, v: &mut String) -> bool {
    ui.label(R::new(label).color(MUTED));
    ui.add(e::TextEdit::singleline(v).desired_width(f32::INFINITY))
        .changed()
}
fn display_result<Rr>(result: Res<Rr>, ok: impl FnOnce(Rr) -> String) -> String {
    match result {
        Ok(x) => ok(x),
        Err(e) => format!("Não concluído: {e}"),
    }
}
impl App {
    fn new(cc: &eframe::CreationContext<'_>) -> Self {
        let mut style = (*cc.egui_ctx.style()).clone();
        style.spacing.item_spacing = e::vec2(8., 8.);
        style.spacing.button_padding = e::vec2(10., 6.);
        style.visuals = e::Visuals::dark();
        style.visuals.panel_fill = BG;
        style.visuals.window_fill = PANEL;
        style.visuals.override_text_color = Some(TEXT);
        style.visuals.widgets.noninteractive.fg_stroke.color = MUTED;
        style.visuals.widgets.inactive.bg_fill = SIDE;
        style.visuals.widgets.hovered.bg_fill = LINE;
        style.visuals.selection.bg_fill = C::from_rgb(39, 89, 79);
        cc.egui_ctx.set_style(style);
        let (dir, l, status) = match data_dir().and_then(|p| lock(&p).map(|l| (p, l))) {
            Ok((p, l)) => (
                Some(p),
                Some(l),
                "Tudo local. Nenhum ajuste é aplicado ao abrir o app.".into(),
            ),
            Err(e) => (None, None, e),
        };
        let profiles = dir
            .as_ref()
            .map(|d| d.join("perfis.json"))
            .filter(|p| p.exists())
            .and_then(|p| read_json(&p).ok())
            .unwrap_or_else(Vec::new);
        let editing = profiles.first().cloned().unwrap_or_default();
        let (tx_job, rx_job) = mpsc::channel();
        let storage_path = std::env::var("USERPROFILE").unwrap_or_default();
        Self {
            dir,
            _lock: l,
            screen: 0,
            status,
            rx: telemetry(),
            samples: VecDeque::new(),
            key: true,
            tx_job,
            rx_job,
            busy: false,
            profiles,
            selected: 0,
            editing,
            plans: Vec::new(),
            child: None,
            profile_confirm: false,
            background_review: false,
            captures: [String::new(), String::new()],
            bench: [None, None],
            exe_filter: String::new(),
            ini: String::new(),
            quality: 1,
            scale: 75,
            cap: 60,
            preview: None,
            graphics_confirm: false,
            inv_mode: 0,
            inv: String::new(),
            filter: String::new(),
            storage_path,
            storage: None,
        }
    }
    fn mark(&mut self) {
        if let Some(d) = &self.dir {
            self.status = display_result(save_capture(d, &self.samples), |p| {
                format!(
                    "Travada salva: {}",
                    p.file_name().unwrap_or_default().to_string_lossy()
                )
            });
        }
    }
    fn note(&mut self, action: &str) {
        if let Some(d) = &self.dir {
            if let Err(e) = record(d, action, &self.status) {
                self.status
                    .push_str(&format!(" (Histórico indisponível: {e})"));
            }
        }
    }
    fn process(&mut self) {
        while let Ok(t) = self.rx.try_recv() {
            match t {
                Tick::Sample(s) => push(&mut self.samples, s),
                Tick::Mark => self.mark(),
                Tick::HotkeyUnavailable => self.key = false,
            }
        }
        while let Ok(j) = self.rx_job.try_recv() {
            self.busy = false;
            match j {
                Job::Inv(r) => match r {
                    Ok(v) => {
                        self.inv = v;
                        self.status = "Inventário atualizado.".into();
                    }
                    Err(e) => self.status = e,
                },
                Job::Scan(r) => match r {
                    Ok(v) => {
                        self.storage = Some(v);
                        self.status = "Análise de espaço concluída.".into();
                    }
                    Err(e) => self.status = e,
                },
                Job::Bench(i, r) => match r {
                    Ok(v) => {
                        self.bench[i] = Some(v);
                        self.status = "Captura de quadros importada.".into();
                    }
                    Err(e) => {
                        self.bench[i] = None;
                        self.status = e
                    }
                },
            }
        }
        if let Some(c) = &mut self.child {
            match c.try_wait() {
                Ok(Some(_)) => {
                    self.child = None;
                    self.status = "Jogo encerrado.".into();
                    if let Some(d) = &self.dir {
                        if power_journal(d).exists() {
                            self.status = display_result(restore_power(d, false), |s| s);
                        }
                    }
                    self.note("Fim da sessão");
                }
                Err(e) => {
                    self.child = None;
                    self.status =
                        format!("Perdi o acompanhamento do jogo: {e}. Confira a restauração.");
                }
                Ok(None) => {}
            }
        }
    }
    fn job(&mut self, f: impl FnOnce() -> Job + Send + 'static) {
        if !self.busy {
            let tx = self.tx_job.clone();
            self.busy = true;
            std::thread::spawn(move || {
                let _ = tx.send(f());
            });
        }
    }
    fn home(&mut self, ui: &mut e::Ui) {
        title(
            ui,
            "Diagnóstico • ao vivo",
            "O que está pesando?",
            "Veja os sinais do Windows e guarde os segundos anteriores a uma travada.",
        );
        let s = self.samples.back().cloned().unwrap_or_default();
        ui.columns(4, |c| {
            metric(&mut c[0], "CPU", s.cpu, "todas as CPUs");
            metric(&mut c[1], "RAM", s.ram, "memória física");
            metric(&mut c[2], "DISCO", s.disk, "atividade total");
            metric(
                &mut c[3],
                "GPU 3D",
                s.gpu,
                s.gpu_engine.as_deref().unwrap_or("motor mais ativo"),
            );
        });
        card(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(R::new("Últimas 65 amostras").strong().size(17.));
                ui.label(R::new("CPU").color(ACC));
                ui.label(R::new("RAM").color(BLUE));
                ui.label(R::new("DISCO").color(GOLD));
                ui.label(R::new("GPU").color(C::LIGHT_RED));
            });
            let rows = &self.samples;
            graph(
                ui,
                &[
                    (rows.iter().map(|s| s.cpu).collect(), ACC),
                    (rows.iter().map(|s| s.ram).collect(), BLUE),
                    (rows.iter().map(|s| s.disk).collect(), GOLD),
                    (rows.iter().map(|s| s.gpu).collect(), C::LIGHT_RED),
                ],
                100.,
                133.,
            );
            ui.label(R::new("— significa indisponível, não zero. O pico 3D é do motor/PID mais ativo; não é uma medida de toda a GPU.").small().color(MUTED));
        });
        card(ui, |ui| {
            ui.label(R::new("Por onde começar").strong().size(17.));
            for x in suggestions(&s) {
                ui.label(x);
            }
            ui.horizontal(|ui| {
                if primary(
                    ui,
                    "Salvar a última travada",
                    self.dir.is_some() && !self.samples.is_empty(),
                ) {
                    self.mark();
                }
                ui.label(
                    R::new(if self.key {
                        "Atalho global: Ctrl + Alt + F9"
                    } else {
                        "Atalho global ocupado. Use o botão."
                    })
                    .color(MUTED),
                );
            });
        });
    }
    fn games(&mut self, ui: &mut e::Ui) {
        title(
            ui,
            "Modo de jogo • reversível",
            "Perfis de jogo",
            "Escolha o executável real e o plano de energia. Nenhum aplicativo é encerrado.",
        );
        let running = self.child.is_some();
        if running {
            ui.label(
                R::new("Sessão ativa. Ao sair do executável, o plano anterior volta.").color(ACC),
            );
        }
        let d = self.dir.clone();
        if let Some(dir) = &d {
            if power_journal(dir).exists() && !running {
                card(ui, |ui| {
                    ui.label(
                        R::new("Há uma sessão de energia pendente")
                            .color(GOLD)
                            .strong(),
                    );
                    ui.label("O app não muda o plano sozinho ao reabrir. Restaure o anterior ou, se outro plano foi escolhido depois, preserve o atual.");
                    ui.horizontal(|ui| {
                        if primary(ui, "Restaurar plano anterior", true) {
                            self.status = display_result(restore_power(dir, false), |s| s);
                        }
                        if ui.button("Manter plano alterado fora do app").clicked() {
                            self.status = display_result(restore_power(dir, true), |s| s);
                        }
                    });
                });
            }
        }
        card(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                for (i, p) in self.profiles.iter().enumerate() {
                    if ui.selectable_label(i == self.selected, &p.name).clicked() {
                        self.selected = i;
                        self.editing = p.clone();
                        self.profile_confirm = false;
                        self.background_review = false;
                    }
                }
                if ui.button("+ Novo perfil").clicked() {
                    self.selected = self.profiles.len();
                    self.editing = Profile::default();
                    self.profile_confirm = false;
                    self.background_review = false;
                }
            });
            if label_path(ui, "Nome do perfil", &mut self.editing.name)
                | label_path(
                    ui,
                    "Caminho completo do .exe (ou arraste o arquivo para esta tela)",
                    &mut self.editing.exe,
                )
            {
                self.profile_confirm = false;
                self.background_review = false;
            }
            ui.horizontal_wrapped(|ui| {
                if ui.button("Listar planos do Windows").clicked() {
                    match plans() {
                        Ok(x) => {
                            self.plans = x;
                            self.status = "Planos atualizados.".into();
                        }
                        Err(e) => self.status = e,
                    }
                }
                let selected = if self.editing.plan.is_empty() {
                    "Sem alterar energia"
                } else {
                    self.plans
                        .iter()
                        .find(|x| x.0 == self.editing.plan)
                        .map_or("Plano salvo", |x| x.1.as_str())
                };
                e::ComboBox::from_id_salt("plano")
                    .selected_text(selected)
                    .show_ui(ui, |ui| {
                        if ui
                            .selectable_value(
                                &mut self.editing.plan,
                                String::new(),
                                "Sem alterar energia",
                            )
                            .changed()
                        {
                            self.profile_confirm = false;
                        }
                        for (id, n) in &self.plans {
                            if ui
                                .selectable_value(&mut self.editing.plan, id.clone(), n)
                                .changed()
                            {
                                self.profile_confirm = false;
                            }
                        }
                    });
                if ui.button("Preferência de GPU por jogo ↗").clicked() {
                    self.status = display_result(open_system("gpu"), |_| {
                        "Configurações gráficas abertas.".into()
                    });
                }
            });
            ui.label(R::new("Lista pessoal do que revisar antes de jogar (overlays, sincronização, download, gravação)").color(MUTED));
            if ui
                .add(
                    e::TextEdit::multiline(&mut self.editing.checklist)
                        .desired_width(f32::INFINITY)
                        .desired_rows(2),
                )
                .changed()
            {
                self.background_review = false;
            }
            if !self.editing.checklist.trim().is_empty() {
                ui.checkbox(
                    &mut self.background_review,
                    "Revisei a lista e salvei meu trabalho antes de jogar.",
                );
            }
            ui.label(R::new("Prefira o executável do jogo, não um launcher que se encerra cedo. Planos do Windows podem afetar outras pessoas e a bateria.").small().color(MUTED));
            ui.checkbox(
                &mut self.profile_confirm,
                "Quero abrir este executável e aplicar somente o plano mostrado.",
            );
            ui.horizontal_wrapped(|ui| {
                if primary(
                    ui,
                    "Salvar perfil",
                    d.is_some() && !self.editing.name.trim().is_empty(),
                ) {
                    let mut updated = self.profiles.clone();
                    if self.selected < updated.len() {
                        updated[self.selected] = self.editing.clone();
                    } else {
                        updated.push(self.editing.clone());
                    }
                    let dir = d.as_ref().unwrap();
                    match save_profiles(dir, &updated) {
                        Ok(()) => {
                            self.profiles = updated;
                            self.selected = self.selected.min(self.profiles.len() - 1);
                            self.status = "Perfil salvo.".into();
                            self.note("Perfil de jogo");
                        }
                        Err(e) => self.status = e,
                    }
                }
                if primary(
                    ui,
                    "Iniciar sessão",
                    d.is_some()
                        && !running
                        && self.profile_confirm
                        && !self.editing.exe.trim().is_empty()
                        && (self.editing.checklist.trim().is_empty() || self.background_review),
                ) {
                    self.profile_confirm = false;
                    self.background_review = false;
                    match launch(d.as_ref().unwrap(), &self.editing) {
                        Ok(c) => {
                            self.child = Some(c);
                            self.status = "Sessão iniciada. Nenhum outro app foi encerrado.".into();
                            self.note("Sessão de jogo");
                        }
                        Err(e) => self.status = e,
                    }
                }
                if running && ui.button("Encerrar apenas o modo de jogo").clicked() {
                    self.child = None;
                    self.status = "O jogo continua aberto.".into();
                    if let Some(dir) = &d {
                        if power_journal(dir).exists() {
                            self.status = display_result(restore_power(dir, false), |s| {
                                format!("{s} O jogo continua aberto.")
                            });
                        }
                    }
                }
            });
        });
    }
    fn fps(&mut self, ui: &mut e::Ui) {
        title(
            ui,
            "Comparação • antes e depois",
            "Medição de FPS",
            "Importe capturas CSV reais do PresentMon. O app não injeta nada no jogo.",
        );
        card(ui, |ui| {
            label_path(
                ui,
                "Executável para filtrar (opcional; exemplo: jogo.exe)",
                &mut self.exe_filter,
            );
            for (i, label) in ["Antes", "Depois"].iter().enumerate() {
                let changed = label_path(
                    ui,
                    &format!("{label}: caminho completo do CSV"),
                    &mut self.captures[i],
                );
                if changed {
                    self.bench[i] = None;
                }
                if primary(
                    ui,
                    &format!("Importar {label}"),
                    !self.busy && !self.captures[i].trim().is_empty(),
                ) {
                    let p = PathBuf::from(self.captures[i].trim().trim_matches('"'));
                    let filter = self.exe_filter.clone();
                    self.job(move || {
                        Job::Bench(
                            i,
                            limited(&p, 32 * 1024 * 1024)
                                .and_then(|x| String::from_utf8(x).map_err(err))
                                .and_then(|x| benchmark(&x, &filter)),
                        )
                    });
                }
            }
        });
        ui.columns(2, |c| {
            for (i, u) in c.iter_mut().enumerate() {
                if let Some(b) = &self.bench[i] {
                    card(u, |u| {
                        u.label(
                            R::new(if i == 0 { "ANTES" } else { "DEPOIS" })
                                .color(ACC)
                                .strong(),
                        );
                        u.label(R::new(format!("{:.1} FPS", b.fps)).size(24.).strong());
                        u.label(format!("1% low: {:.1} FPS  ·  P99: {:.1} ms", b.low, b.p99));
                        u.label(format!(
                            "≥50 ms: {}  ·  {} quadros  ·  {:.0} s",
                            b.spikes, b.count, b.seconds
                        ));
                        u.label(
                            R::new(format!("{} · {} · {}", b.application, b.metric, b.stream))
                                .small()
                                .color(MUTED),
                        );
                        if b.other_rows > 0 {
                            u.label(
                                R::new(format!(
                                    "{} quadros de fluxos secundários ignorados",
                                    b.other_rows
                                ))
                                .small()
                                .color(MUTED),
                            );
                        }
                    });
                }
            }
        });
        if let (Some(a), Some(b)) = (&self.bench[0], &self.bench[1]) {
            card(ui, |ui| {
                if comparable(a, b) {
                    ui.label(
                        R::new(format!(
                            "{:+.1}% FPS médio  ·  {:+.2} ms P99",
                            100.0 * (b.fps / a.fps - 1.0),
                            b.p99 - a.p99
                        ))
                        .color(ACC)
                        .strong()
                        .size(20.),
                    );
                } else {
                    ui.label(
                        R::new(
                            "Comparação bloqueada: use o mesmo jogo e a mesma coluna de medição.",
                        )
                        .color(GOLD),
                    );
                }
                let ceiling = a.graph.iter().chain(&b.graph).copied().fold(16., f64::max);
                graph(
                    ui,
                    &[
                        (a.graph.iter().copied().map(Some).collect(), BLUE),
                        (b.graph.iter().copied().map(Some).collect(), ACC),
                    ],
                    ceiling,
                    120.,
                );
                ui.label(R::new(format!("Azul = antes, verde = depois. Picos por trecho, escala de 0 a {ceiling:.0} ms. Repita a mesma cena, resolução e duração.")).small().color(MUTED));
            });
        }
    }
    fn graphics(&mut self, ui: &mut e::Ui) {
        title(
            ui,
            "Configuração • backup e desfazer",
            "Gráficos do jogo",
            "Unreal Engine: escala interna, sombras, texturas, efeitos e limite de quadros.",
        );
        let d = self.dir.clone();
        let pending = d.as_ref().is_some_and(|x| graphics_journal(x).exists());
        card(ui, |ui| {
            ui.label("Feche o jogo antes de gravar ou desfazer. Escolha um GameUserSettings.ini do seu LocalAppData, dentro de Saved/Config.");
            let mut dirty = label_path(ui, "Caminho completo do INI", &mut self.ini);
            dirty |= ui
                .add(
                    e::Slider::new(&mut self.quality, 0..=3)
                        .text("Nível das sombras, texturas, efeitos"),
                )
                .changed();
            dirty |= ui
                .add(
                    e::Slider::new(&mut self.scale, 50..=100)
                        .suffix("%")
                        .text("Escala de resolução"),
                )
                .changed();
            dirty |= ui
                .add(e::Slider::new(&mut self.cap, 30..=360).text("Limite (FPS)"))
                .changed();
            if dirty {
                self.preview = None;
                self.graphics_confirm = false;
            }
            if primary(ui, "Gerar prévia", !self.ini.trim().is_empty() && !pending) {
                match preview_cfg(&self.ini, self.quality, self.scale, self.cap) {
                    Ok(x) => {
                        self.preview = Some(x);
                        self.status = "Prévia pronta. O arquivo não foi alterado.".into();
                    }
                    Err(e) => self.status = e,
                }
            }
            if let Some(p) = &self.preview {
                ui.label(R::new("Chaves geradas").strong().color(ACC));
                for x in p.after.lines().filter(|s| {
                    [
                        "sg.ResolutionQuality=",
                        "sg.ShadowQuality=",
                        "sg.TextureQuality=",
                        "sg.EffectsQuality=",
                        "FrameRateLimit=",
                    ]
                    .iter()
                    .any(|k| s.starts_with(k))
                }) {
                    ui.monospace(x);
                }
                ui.checkbox(
                    &mut self.graphics_confirm,
                    "Fechei o jogo. Quero gravar no arquivo selecionado.",
                );
            }
            if primary(
                ui,
                "Salvar com backup",
                d.is_some() && !pending && self.preview.is_some() && self.graphics_confirm,
            ) {
                self.status = display_result(
                    apply_cfg(d.as_ref().unwrap(), self.preview.as_ref().unwrap()),
                    |_| "INI atualizado. O original está guardado.".into(),
                );
                self.preview = None;
                self.graphics_confirm = false;
                self.note("Ajuste gráfico");
            }
        });
        if let Some(dir) = d.as_ref().filter(|_| pending) {
            card(ui, |ui| {
                ui.label(
                    R::new("Há um ajuste gráfico com backup")
                        .color(GOLD)
                        .strong(),
                );
                ui.horizontal_wrapped(|ui| {
                    if ui.button("Desfazer e restaurar o original").clicked() {
                        self.status = display_result(undo_cfg(dir), |_| {
                            "Configuração original restaurada.".into()
                        });
                    }
                    if ui.button("Manter ajuste e arquivar backup").clicked() {
                        self.status = display_result(commit_cfg(dir), |p| {
                            format!("Backup arquivado: {}", p.display())
                        });
                    }
                });
            });
        }
    }
    fn windows(&mut self, ui: &mut e::Ui) {
        title(ui,"Inventário • sem alterações automáticas","Windows","Confira inicialização, tarefas, serviços e atividade de processos antes de mudar qualquer coisa.");
        let modes = [
            ("Processos", "process"),
            ("Inicialização", "startup"),
            ("Tarefas", "tasks"),
            ("Serviços", "services"),
        ];
        card(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                for (i, (n, _)) in modes.iter().enumerate() {
                    if ui
                        .add_enabled(!self.busy, e::Button::new(*n).selected(i == self.inv_mode))
                        .clicked()
                    {
                        self.inv_mode = i;
                        self.inv.clear();
                    }
                }
                if primary(ui, "Carregar inventário", !self.busy) {
                    let name = modes[self.inv_mode].1;
                    self.job(move || Job::Inv(inventory(name)));
                }
            });
            if self.inv_mode == 0 {
                ui.label(R::new("CPU por processo pode superar 100% por usar vários núcleos. E/S inclui outros dispositivos além do disco.").color(MUTED));
            }
            ui.horizontal_wrapped(|ui| {
                for (t, k) in [
                    ("Inicialização", "startup"),
                    ("Agendador", "tasks"),
                    ("Serviços", "services"),
                    ("Modo de Jogo", "game"),
                    ("Notificações", "focus"),
                ] {
                    if ui.button(format!("{t} ↗")).clicked() {
                        self.status = display_result(open_system(k), |_| {
                            format!("{t}: painel do Windows aberto.")
                        });
                    }
                }
            });
        });
        if !self.inv.is_empty() {
            card(ui, |ui| {
                label_path(ui, "Filtrar inventário", &mut self.filter);
                let filter = self.filter.to_lowercase();
                e::ScrollArea::both()
                    .auto_shrink([false, false])
                    .max_height(360.)
                    .show(ui, |ui| {
                        for x in self
                            .inv
                            .lines()
                            .filter(|s| filter.is_empty() || s.to_lowercase().contains(&filter))
                            .take(1200)
                        {
                            ui.monospace(x);
                        }
                    });
            });
        }
    }
    fn history_view(&mut self, ui: &mut e::Ui) {
        title(
            ui,
            "Histórico • local",
            "O que foi ajustado?",
            "Veja ações recentes do Quadro Leve. Registros e backups ficam só neste PC.",
        );
        let events = self.dir.as_deref().map(history).unwrap_or_default();
        if events.is_empty() {
            card(ui, |ui| {
                ui.label("Ainda não há ajustes registrados.");
            });
        }
        for e in events {
            card(ui, |ui| {
                ui.label(R::new(e.action).color(ACC).strong());
                ui.label(e.detail);
                ui.label(
                    R::new(format!("Registro Unix UTC: {}", e.at))
                        .small()
                        .color(MUTED),
                );
            });
        }
    }
    fn storage_view(&mut self, ui: &mut e::Ui) {
        title(
            ui,
            "Armazenamento • somente leitura",
            "Onde foi o espaço?",
            "Analise uma pasta e veja o tamanho lógico dos seus maiores itens.",
        );
        card(ui, |ui| {
            label_path(ui, "Pasta local", &mut self.storage_path);
            ui.horizontal(|ui| {
                if primary(
                    ui,
                    "Analisar espaço",
                    !self.busy && !self.storage_path.trim().is_empty(),
                ) {
                    let p = self.storage_path.clone();
                    self.job(move || Job::Scan(storage(&p)));
                }
                if ui.button("Sensor de Armazenamento ↗").clicked() {
                    self.status = display_result(open_system("storage"), |_| {
                        "Configurações de armazenamento abertas.".into()
                    });
                }
            });
            ui.label(R::new("Não apaga nada. Ignora links e pastas inacessíveis. Contagem por caminho; não mede o espaço físico liberável.").color(MUTED));
        });
        if let Some(s) = &self.storage {
            card(ui, |ui| {
                ui.label(
                    R::new(format!(
                        "{:.2} GiB • {} arquivos",
                        s.total as f64 / (1u64 << 30) as f64,
                        s.count
                    ))
                    .size(22.)
                    .strong(),
                );
                ui.label(format!(
                    "{} entradas ignoradas{}",
                    s.skipped,
                    if s.limited {
                        " · análise parcial (limite atingido)"
                    } else {
                        ""
                    }
                ));
                for (n, b) in &s.rows {
                    ui.add(
                        e::ProgressBar::new(if s.total == 0 {
                            0.
                        } else {
                            *b as f32 / s.total as f32
                        })
                        .fill(ACC)
                        .text(format!("{:.1} MiB", *b as f64 / 1048576.)),
                    );
                    ui.label(n);
                }
            });
        }
    }
}
impl eframe::App for App {
    fn update(&mut self, ctx: &e::Context, _: &mut eframe::Frame) {
        self.process();
        let dropped = ctx.input(|i| i.raw.dropped_files.iter().find_map(|f| f.path.clone()));
        if let Some(p) = dropped {
            let v = p.to_string_lossy().into_owned();
            match self.screen {
                1 => {
                    self.editing.exe = v;
                    self.profile_confirm = false;
                    self.background_review = false;
                }
                2 => {
                    let ix = usize::from(!self.captures[0].is_empty());
                    self.captures[ix] = v;
                    self.bench[ix] = None;
                }
                3 => {
                    self.ini = v;
                    self.preview = None;
                    self.graphics_confirm = false;
                }
                5 => self.storage_path = v,
                _ => {}
            }
        }
        e::SidePanel::left("sidebar")
            .exact_width(205.)
            .resizable(false)
            .frame(e::Frame::new().fill(SIDE).inner_margin(16.))
            .show(ctx, |ui| {
                ui.add_space(4.);
                ui.label(R::new("◈  QUADRO LEVE").size(19.).color(ACC).strong());
                ui.label(
                    R::new("CONTROLE DE DESEMPENHO")
                        .size(9.)
                        .color(MUTED)
                        .strong(),
                );
                ui.add_space(18.);
                for (i, (n, label)) in TABS.iter().enumerate() {
                    if ui
                        .add_sized(
                            [172., 36.],
                            e::Button::new(
                                R::new(format!("{n}   {label}")).color(if i == self.screen {
                                    ACC
                                } else {
                                    TEXT
                                }),
                            )
                            .selected(i == self.screen),
                        )
                        .clicked()
                    {
                        self.screen = i;
                    }
                }
                ui.with_layout(e::Layout::bottom_up(e::Align::Min), |ui| {
                    ui.label(R::new("v0.1.0  •  Windows x64").color(MUTED).small());
                    if let Some(d) = &self.dir {
                        if ui.button("Abrir pasta de dados").clicked() {
                            self.status =
                                display_result(open_path(d), |_| "Pasta de dados aberta.".into());
                        }
                    }
                    ui.label(R::new("●  LOCAL / SEM ENVIO DE DADOS").size(9.).color(ACC));
                });
            });
        e::TopBottomPanel::bottom("status")
            .frame(e::Frame::new().fill(SIDE).inner_margin(9.))
            .show(ctx, |ui| {
                ui.horizontal_wrapped(|ui| {
                    if self.busy {
                        ui.spinner();
                    }
                    ui.label(R::new(&self.status).color(MUTED));
                });
            });
        e::CentralPanel::default()
            .frame(e::Frame::new().fill(BG).inner_margin(19.))
            .show(ctx, |ui| {
                e::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .show(ui, |ui| match self.screen {
                        0 => self.home(ui),
                        1 => self.games(ui),
                        2 => self.fps(ui),
                        3 => self.graphics(ui),
                        4 => self.windows(ui),
                        5 => self.storage_view(ui),
                        _ => self.history_view(ui),
                    });
            });
        ctx.request_repaint_after(Duration::from_millis(
            if self.busy || self.child.is_some() {
                250
            } else {
                500
            },
        ));
    }
    fn on_exit(&mut self, _: Option<&eframe::glow::Context>) {
        if self.child.is_some() {
            if let Some(d) = &self.dir {
                if power_journal(d).exists() {
                    let _ = restore_power(d, false);
                }
            }
        }
    }
}
