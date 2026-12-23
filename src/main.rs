#![windows_subsystem = "windows"]
mod duplicates;
mod rustyfiles;
mod sections;
use sections::{Sections, Selection};
mod sort;
mod watch;
use nwg::Event::*;
use sort::{History, Plan, AUTO};
use std::time::{Duration, Instant};
use std::{
    cell::{Cell, RefCell},
    path::PathBuf,
    rc::Rc,
    sync::mpsc,
};
use watch::Watch;

const PAGE: usize = 8;
enum Job {
    Scan(PathBuf, usize, Selection),
    Duplicates(PathBuf, usize, Selection),
    Apply(Box<Plan>),
    Undo,
}
#[derive(Default)]
struct Ui {
    window: nwg::Window,
    icon: nwg::Icon,
    duplicates: nwg::Button,
    browse: nwg::Button,
    path: nwg::TextInput,
    depth: nwg::ComboBox<&'static str>,
    title: nwg::Label,
    sections: RefCell<Sections>,
    folder_title: nwg::Label,
    rows: [nwg::CheckBox; PAGE],
    all: nwg::Button,
    none: nwg::Button,
    prev: nwg::Button,
    next: nwg::Button,
    page: nwg::Label,
    hint: nwg::Label,
    status: nwg::Label,
    report: nwg::TextBox,
    scan: nwg::Button,
    apply: nwg::Button,
    undo: nwg::Button,
    notice: nwg::Notice,
    tick: nwg::Notice,
    watch: RefCell<Option<Watch>>,
    pending: Cell<Option<Instant>>,
    modal: Cell<bool>,
    picker: nwg::FileDialog,
    busy: Cell<bool>,
    plan: RefCell<Option<Plan>>,
}
impl Ui {
    fn build(&mut self) -> Result<(), nwg::NwgError> {
        self.icon = nwg::EmbedResource::load(None)?
            .icon(1, None)
            .unwrap_or_default();
        nwg::Window::builder()
            .icon(Some(&self.icon))
            .size((880, 556))
            .center(true)
            .title("MediaSort   •   Сортировка и дубликаты")
            .flags(
                nwg::WindowFlags::WINDOW
                    | nwg::WindowFlags::VISIBLE
                    | nwg::WindowFlags::MINIMIZE_BOX,
            )
            .build(&mut self.window)?;
        let w = &self.window;
        nwg::Label::builder()
            .parent(w)
            .position((20, 12))
            .size((840, 22))
            .text("Папка архива и структура подборок")
            .build(&mut self.title)?;
        let arg = std::env::args_os()
            .nth(1)
            .map(PathBuf::from)
            .filter(|p| p.is_dir())
            .or_else(sections::last_root)
            .unwrap_or_default();
        nwg::TextInput::builder()
            .parent(w)
            .position((20, 38))
            .size((705, 30))
            .text(&arg.to_string_lossy())
            .build(&mut self.path)?;
        nwg::Button::builder()
            .parent(w)
            .position((735, 37))
            .size((125, 32))
            .text("Обзор…")
            .build(&mut self.browse)?;
        nwg::ComboBox::builder()
            .parent(w)
            .position((20, 79))
            .size((840, 160))
            .collection(vec![
                "Выбранная папка — одна подборка",
                "Один уровень   •   Выбранная папка → подборки",
                "Два уровня   •   Архив → любые разделы → подборки",
                "Авто   •   Архив → разделы → подборки и группы подборок",
            ])
            .selected_index(Some(AUTO))
            .build(&mut self.depth)?;
        nwg::Label::builder()
            .parent(w)
            .position((20, 122))
            .size((245, 24))
            .text("Разделы архива")
            .build(&mut self.folder_title)?;
        nwg::Button::builder()
            .parent(w)
            .position((20, 151))
            .size((110, 30))
            .text("Выбрать все")
            .build(&mut self.all)?;
        nwg::Button::builder()
            .parent(w)
            .position((137, 151))
            .size((110, 30))
            .text("Снять все")
            .build(&mut self.none)?;
        for (i, row) in self.rows.iter_mut().enumerate() {
            nwg::CheckBox::builder()
                .parent(w)
                .position((20, 190 + i as i32 * 29))
                .size((235, 26))
                .build(row)?;
        }
        nwg::Button::builder()
            .parent(w)
            .position((20, 429))
            .size((52, 30))
            .text("←")
            .build(&mut self.prev)?;
        nwg::Label::builder()
            .parent(w)
            .position((92, 434))
            .size((100, 22))
            .build(&mut self.page)?;
        nwg::Button::builder()
            .parent(w)
            .position((195, 429))
            .size((52, 30))
            .text("→")
            .build(&mut self.next)?;
        nwg::Label::builder().parent(w).position((20,469)).size((840,25)).text("При запуске отмечены новые разделы. «Дубликаты · Blue» перезапустит RustyFiles после записи меток.").build(&mut self.hint)?;
        nwg::Label::builder()
            .parent(w)
            .position((266, 122))
            .size((594, 24))
            .text("2. Проверьте результат анализа перед сортировкой")
            .build(&mut self.status)?;
        nwg::TextBox::builder()
            .parent(w)
            .position((266, 151))
            .size((594, 308))
            .readonly(true)
            .limit(500000)
            .text("Нажмите «Анализ». На этом этапе файлы не перемещаются.")
            .build(&mut self.report)?;
        nwg::Button::builder()
            .parent(w)
            .position((20, 500))
            .size((145, 38))
            .text("Анализ")
            .build(&mut self.scan)?;
        nwg::Button::builder()
            .parent(w)
            .position((175, 500))
            .size((185, 38))
            .text("Сортировать")
            .enabled(false)
            .build(&mut self.apply)?;
        nwg::Button::builder()
            .parent(w)
            .position((370, 500))
            .size((225, 38))
            .text("Дубликаты · Blue")
            .build(&mut self.duplicates)?;
        nwg::Button::builder()
            .parent(w)
            .position((605, 500))
            .size((255, 38))
            .text("Отменить сортировку")
            .enabled(false)
            .build(&mut self.undo)?;
        nwg::Notice::builder().parent(w).build(&mut self.notice)?;
        nwg::Notice::builder().parent(w).build(&mut self.tick)?;
        nwg::FileDialog::builder()
            .title("Папка с подборками")
            .action(nwg::FileDialogAction::OpenDirectory)
            .build(&mut self.picker)
    }
    fn ask(&self, text: &str) -> bool {
        self.modal.set(true);
        let yes = nwg::modal_message(
            &self.window,
            &nwg::MessageParams {
                title: "MediaSort",
                content: text,
                buttons: nwg::MessageButtons::YesNo,
                icons: nwg::MessageIcons::Question,
            },
        ) == nwg::MessageChoice::Yes;
        self.modal.set(false);
        yes
    }
    fn show_sections(&self) {
        let mut s = self.sections.borrow_mut();
        let pages = s.names.len().div_ceil(PAGE).max(1);
        s.page = s.page.min(pages - 1);
        self.folder_title.set_text(&format!(
            "Разделы: выбрано {} из {}",
            s.selected.len(),
            s.names.len()
        ));
        for (i, row) in self.rows.iter().enumerate() {
            let name = s.names.get(s.page * PAGE + i);
            row.set_visible(name.is_some());
            if let Some(name) = name {
                row.set_text(&name.to_string_lossy().replace('&', "&&"));
                row.set_check_state(if s.selected.contains(name) {
                    nwg::CheckBoxState::Checked
                } else {
                    nwg::CheckBoxState::Unchecked
                });
            }
        }
        self.prev.set_visible(pages > 1);
        self.next.set_visible(pages > 1);
        self.page.set_visible(pages > 1);
        self.prev.set_enabled(s.page > 0);
        self.next.set_enabled(s.page + 1 < pages);
        self.page
            .set_text(&format!("Стр. {} / {pages}", s.page + 1));
        self.all
            .set_enabled(!self.busy.get() && s.selected.len() < s.names.len());
        self.none
            .set_enabled(!self.busy.get() && !s.selected.is_empty());
    }
    fn section_click(&self, h: nwg::ControlHandle) -> bool {
        let mut s = self.sections.borrow_mut();
        if h == self.prev.handle || h == self.next.handle {
            s.page = if h == self.prev.handle {
                s.page.saturating_sub(1)
            } else {
                s.page + 1
            };
            drop(s);
            self.show_sections();
            return true;
        }
        if h == self.all.handle {
            s.selected = s.names.iter().cloned().collect();
        } else if h == self.none.handle {
            s.selected.clear();
        } else if let Some(i) = self.rows.iter().position(|row| row.handle == h) {
            let Some(name) = s.names.get(s.page * PAGE + i).cloned() else {
                return true;
            };
            if self.rows[i].check_state() == nwg::CheckBoxState::Checked {
                s.selected.insert(name);
            } else {
                s.selected.remove(&name);
            }
        } else {
            return false;
        }
        s.remember_selection();
        drop(s);
        self.plan.take();
        self.apply.set_enabled(false);
        self.duplicates.set_enabled(false);
        self.show_sections();
        self.report.set_text("Выбор изменён. Обновление анализа…");
        self.pending
            .set(Some(Instant::now() + Duration::from_millis(200)));
        true
    }
    fn scan(&self, tx: &mpsc::Sender<Job>) {
        let path = PathBuf::from(self.path.text().trim().trim_matches('"'));
        self.pending.set(None);
        if path.as_os_str().is_empty() {
            self.show_sections();
            self.apply.set_enabled(false);
            self.duplicates.set_enabled(false);
            self.status.set_text("Выберите архив кнопкой «Обзор…»");
            self.report.set_text(
                "Анализ начнётся автоматически. Для перемещения файлов нажмите «Сортировать».",
            );
            return;
        }
        if self.watch.borrow().is_none() && path.is_absolute() && path.parent().is_some() {
            self.watch.replace(Watch::open(&path).ok());
        }
        self.status.set_text(if self.watch.borrow().is_some() {
            "Автоанализ включён  •  Новые папки появятся здесь после копирования"
        } else {
            "Автоанализ недоступен  •  Проверьте путь и нажмите «Анализ»"
        });
        self.plan.take();
        self.apply.set_enabled(false);
        self.duplicates.set_enabled(false);
        let loaded = self.sections.borrow_mut().load(&path);
        if let Err(e) = loaded {
            self.sections.replace(Sections::default());
            self.show_sections();
            self.report
                .set_text(&format!("Не удалось открыть список разделов: {e}"));
            return;
        }
        self.show_sections();
        let selected = self.sections.borrow().selected.clone();
        let depth = self.depth.selection().unwrap_or(AUTO);
        if selected.is_empty() && (depth != 0 || !self.sections.borrow().names.is_empty()) {
            self.report.set_text(
                "Новых разделов нет или выбор снят. Для повторного анализа отметьте разделы слева.",
            );
            return;
        }
        self.lock(true);
        self.report.set_text("Анализ папок…");
        let _ = tx.send(Job::Scan(path, depth, selected));
    }
    fn check_changes(&self) -> bool {
        let change = self.watch.borrow().as_ref().map(Watch::changed);
        match change {
            Some(Ok(true)) => {
                self.plan.take();
                self.apply.set_enabled(false);
                self.status
                    .set_text("Обнаружены изменения  •  Ожидание окончания копирования…");
                self.pending
                    .set(Some(Instant::now() + Duration::from_secs(2)));
                true
            }
            Some(Err(_)) => {
                self.watch.take();
                self.plan.take();
                self.apply.set_enabled(false);
                self.status
                    .set_text("Наблюдение прервано. Проверьте путь и нажмите «Анализ».");
                true
            }
            _ => false,
        }
    }
    fn lock(&self, busy: bool) {
        self.busy.set(busy);
        self.scan.set_enabled(!busy);
        self.duplicates.set_enabled(
            !busy
                && !self.sections.borrow().selected.is_empty()
                && self.depth.selection() != Some(0),
        );
        for row in &self.rows {
            row.set_enabled(!busy);
        }
        self.show_sections();
        self.browse.set_enabled(!busy);
        self.depth.set_enabled(!busy);
        self.path.set_enabled(!busy);
        self.apply
            .set_enabled(!busy && self.plan.borrow().is_some());
        if busy {
            self.undo.set_enabled(false)
        }
    }
}
fn run() -> Result<(), nwg::NwgError> {
    nwg::init()?;
    nwg::Font::set_global_family("Segoe UI")?;
    let mut ui = Ui::default();
    ui.build()?;
    let ui = Rc::new(ui);
    let (tx, rx) = mpsc::channel();
    let (send, recv) = mpsc::channel();
    let notice = ui.notice.sender();
    let tick = ui.tick.sender();
    std::thread::spawn(move || loop {
        std::thread::sleep(Duration::from_millis(500));
        tick.notice();
    });
    std::thread::spawn(move || {
        let mut history = History::default();
        let mut last_operation = String::new();
        for job in rx {
            let mut plan = None;
            let scanning = matches!(job, Job::Scan(..));
            let tagging = matches!(job, Job::Duplicates(..));
            let result = match job {
                Job::Scan(p, d, s) => Plan::scan_selected(p, d, s).map(|p| {
                    let s = p.preview();
                    if p.changed() {
                        plan = Some(p)
                    }
                    s
                }),
                Job::Apply(p) => history.apply(*p),
                Job::Duplicates(p, d, s) => duplicates::run(p, d, s),
                Job::Undo => history.undo(),
            };
            let completed = scanning && result.is_ok();
            let mut text=result.unwrap_or_else(|e|format!("Операция остановлена: {e}\nЕсли часть файлов уже перемещена, можно воспользоваться отменой."));
            if scanning {
                text.push_str(&last_operation);
            } else if !tagging {
                last_operation = format!("\n\nПоследняя операция:\n{text}");
            }
            if send
                .send((plan, text, history.available(), completed))
                .is_err()
            {
                break;
            }
            notice.notice()
        }
    });
    ui.scan(&tx);
    let u = ui.clone();
    let handler = nwg::full_bind_event_handler(&ui.window.handle, move |event, data, h| {
        if event == OnWindowClose {
            if u.busy.get() {
                if let nwg::EventData::OnWindowClose(d) = data {
                    d.close(false)
                }
            } else {
                nwg::stop_thread_dispatch()
            }
            return;
        }
        if event == OnNotice && h == u.notice.handle {
            if let Ok((plan, mut text, undo, completed)) = recv.try_recv() {
                if completed {
                    if let Err(e) = u.sections.borrow().mark_scanned() {
                        text = format!("Не удалось сохранить историю анализа: {e}\n{text}");
                    }
                }
                u.report.set_text_unix2dos(&text);
                u.plan.replace(plan);
                u.lock(false);
                u.undo.set_enabled(undo);
            }
            return;
        }
        if u.busy.get() || u.modal.get() {
            return;
        }
        if event == OnNotice && h == u.tick.handle {
            u.check_changes();
            if u.pending.get().is_some_and(|t| Instant::now() >= t) {
                u.scan(&tx);
            }
            return;
        }
        if event == OnComboxBoxSelection {
            u.scan(&tx);
            return;
        }
        if event == OnTextInput && h == u.path.handle {
            u.watch.take();
            u.sections.replace(Sections::default());
            u.show_sections();
            u.duplicates.set_enabled(false);
            u.pending.set(None);
            u.status
                .set_text("Нажмите «Анализ», чтобы включить наблюдение за выбранной папкой.");
            u.plan.take();
            u.apply.set_enabled(false);
            u.report
                .set_text("Нажмите «Анализ» для проверки выбранных настроек.");
        }
        if event != OnButtonClick {
            return;
        }
        if u.section_click(h) {
            return;
        }
        if h == u.browse.handle {
            u.modal.set(true);
            let selected = u.picker.run(Some(&u.window));
            u.modal.set(false);
            if selected {
                if let Ok(p) = u.picker.get_selected_item() {
                    u.path.set_text(&p.to_string_lossy());
                    u.watch.take();
                    u.scan(&tx);
                }
            }
            return;
        }
        if h == u.scan.handle {
            u.scan(&tx);
            return;
        }
        if h == u.duplicates.handle {
            if u.check_changes() || u.pending.get().is_some() {
                return;
            }
            u.plan.take();
            u.lock(true);
            u.report
                .set_text("Сравнение подборок и обновление меток в RustyFiles…");
            let path = PathBuf::from(u.path.text().trim().trim_matches('"'));
            let _ = tx.send(Job::Duplicates(
                path,
                u.depth.selection().unwrap_or(AUTO),
                u.sections.borrow().selected.clone(),
            ));
            return;
        }
        let job = if h == u.apply.handle {
            if u.check_changes() {
                return;
            }
            let Some(plan) = u.plan.take() else { return };
            Job::Apply(Box::new(plan))
        } else if h == u.undo.handle
            && u.ask("Вернуть файлы последней сортировки на прежние места?")
        {
            Job::Undo
        } else {
            return;
        };
        u.plan.take();
        u.lock(true);
        u.report.set_text("Обработка файлов…");
        let _ = tx.send(job);
    });
    nwg::dispatch_thread_events();
    nwg::unbind_event_handler(&handler);
    Ok(())
}
fn main() {
    if let Err(e) = run() {
        nwg::error_message("MediaSort", &e.to_string());
    }
}
