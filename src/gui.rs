use std::rc::Rc;
use std::sync::mpsc::{Receiver, Sender};
use std::time::{Duration, Instant};

use adw::gio::resources_register_include;
use adw::glib::{ControlFlow, Propagation};
use adw::gtk::{
    Builder, Button, EventControllerScroll, EventControllerScrollFlags, Label, ListBox, ProgressBar,
};
use adw::prelude::*;
use adw::{ActionRow, Application, ApplicationWindow, ButtonContent, Toast, ToastOverlay};
use backend::AudioState;
use log::debug;

use crate::operation::Operation;
use crate::update::{Progress, Update};

pub struct Gui {
    app: Application,
}

#[derive(Default)]
struct Context {
    pulse: Option<Instant>,
}

impl Gui {
    pub fn new(update: Receiver<Update>, operation: Sender<Operation>) -> Self {
        let update = Rc::new(update);

        let app = Application::builder()
            .application_id("com.github.tbuen.audio-gtk")
            .build();

        app.connect_startup(glib::clone!(
            #[strong]
            operation,
            move |_| {
                debug!("startup begin");
                operation.send(Operation::BackendStart).unwrap();
                debug!("startup end");
            }
        ));

        app.connect_activate(glib::clone!(
            #[strong]
            operation,
            move |app| {
                debug!("activate begin");
                let builder = Builder::new();
                let mut context = Context::default();
                Self::build_ui(app, &builder, &operation);
                glib::idle_add_local(glib::clone!(
                    #[strong]
                    update,
                    #[strong]
                    operation,
                    move || Self::thread(&builder, &mut context, &operation, &update)
                ));
                debug!("activate end");
            }
        ));

        app.connect_shutdown(glib::clone!(move |_| {
            debug!("shutdown begin");
            operation.send(Operation::BackendStop).unwrap();
            debug!("shutdown end");
        }));

        Self { app }
    }

    pub fn run(&self) {
        self.app.run();
    }

    fn build_ui(app: &Application, builder: &Builder, operation: &Sender<Operation>) {
        resources_register_include!("resources.gresource").unwrap();

        builder
            .add_from_resource("/com/github/tbuen/audio-gtk/ui/window_main.ui")
            .unwrap();
        builder
            .add_from_resource("/com/github/tbuen/audio-gtk/ui/window_stats.ui")
            .unwrap();

        let window_main: ApplicationWindow = builder.object("window_main").unwrap();
        window_main.set_application(Some(app));
        window_main.present();

        /*builder
        .object::<Button>("button_about")
        .unwrap()
        .connect_clicked(glib::clone!(
            #[strong]
            builder,
            move |_| {
                builder
                    .add_from_resource("/com/github/tbuen/audio-gtk/ui/window_about.ui")
                    .unwrap();
                let window_about: AboutWindow = builder.object("window_about").unwrap();
                window_about.set_application_name(env!("CARGO_PKG_NAME"));
                window_about.set_version(&format!(
                    "{} - backend {}",
                    env!("VERSION"),
                    backend::VERSION
                ));
                window_about.present();
            }
        ));*/

        /*builder
        .object::<Button>("button_stats")
        .unwrap()
        .connect_clicked(clone!(
            #[strong]
            builder,
            move |_| {
                builder.object::<Window>("window_stats").unwrap().present();
            }
        ));*/

        let scroll_controller = EventControllerScroll::new(EventControllerScrollFlags::VERTICAL);
        scroll_controller.connect_scroll(glib::clone!(
            #[strong]
            operation,
            move |_, _dx, dy| {
                if dy < 0.0 {
                    operation.send(Operation::VolumeUp).unwrap();
                } else if dy > 0.0 {
                    operation.send(Operation::VolumeDown).unwrap();
                }
                Propagation::Stop
            }
        ));

        builder
            .object::<Button>("button_volume")
            .unwrap()
            .add_controller(scroll_controller);

        builder
            .object::<Button>("button_sync_files")
            .unwrap()
            .connect_clicked(glib::clone!(
                #[strong]
                operation,
                move |_| {
                    operation.send(Operation::SyncFiles).unwrap();
                }
            ));

        builder
            .object::<Button>("button_sync_tags")
            .unwrap()
            .connect_clicked(glib::clone!(
                #[strong]
                operation,
                move |_| {
                    operation.send(Operation::SyncTags).unwrap();
                }
            ));

        builder
            .object::<Button>("button_files_up")
            .unwrap()
            .connect_clicked(glib::clone!(
                #[strong]
                operation,
                move |_| {
                    operation.send(Operation::FileGoUp).unwrap();
                }
            ));

        builder
            .object::<Button>("button_tags_up")
            .unwrap()
            .connect_clicked(glib::clone!(
                #[strong]
                operation,
                move |_| {
                    operation.send(Operation::TagGoUp).unwrap();
                }
            ));

        builder
            .object::<Button>("button_stop")
            .unwrap()
            .connect_clicked(glib::clone!(
                #[strong]
                operation,
                move |_| {
                    operation.send(Operation::Stop).unwrap();
                }
            ));

        builder
            .object::<Button>("button_pause")
            .unwrap()
            .connect_clicked(glib::clone!(
                #[strong]
                operation,
                move |_| {
                    operation.send(Operation::Pause).unwrap();
                }
            ));

        builder
            .object::<Button>("button_play")
            .unwrap()
            .connect_clicked(glib::clone!(
                #[strong]
                operation,
                move |_| {
                    operation.send(Operation::Play).unwrap();
                }
            ));
    }

    #[allow(clippy::too_many_lines)]
    fn thread(
        builder: &Builder,
        context: &mut Context,
        operation: &Sender<Operation>,
        update: &Receiver<Update>,
    ) -> ControlFlow {
        let mut ret = ControlFlow::Continue;

        if let Some(t) = context.pulse
            && t.elapsed() >= Duration::from_millis(500)
        {
            context.pulse.replace(Instant::now());
            builder
                .object::<ProgressBar>("progressbar_sync")
                .unwrap()
                .pulse();
        }

        if let Ok(update) = update.try_recv() {
            match update {
                Update::Connected => {
                    builder
                        .object::<Button>("button_stats")
                        .unwrap()
                        .set_icon_name("network-wireless-symbolic");
                }
                Update::Disconnected => {
                    builder
                        .object::<Button>("button_stats")
                        .unwrap()
                        .set_icon_name("network-wireless-offline-symbolic");
                }
                Update::Volume(vol) => {
                    if let Some(v) = vol {
                        builder
                            .object::<Button>("button_volume")
                            .unwrap()
                            .set_sensitive(true);
                        builder
                            .object::<ButtonContent>("button_content_volume")
                            .unwrap()
                            .set_label(&format!("{v}dB"));
                    } else {
                        builder
                            .object::<Button>("button_volume")
                            .unwrap()
                            .set_sensitive(false);
                    }
                }
                Update::FileSync(val) => {
                    builder
                        .object::<Button>("button_sync_files")
                        .unwrap()
                        .set_sensitive(val);
                }
                Update::TagSync(val) => {
                    builder
                        .object::<Button>("button_sync_tags")
                        .unwrap()
                        .set_sensitive(val);
                }
                Update::Progress(p) => match p {
                    Progress::None => {
                        context.pulse.take();
                        builder
                            .object::<ProgressBar>("progressbar_sync")
                            .unwrap()
                            .set_fraction(0.0);
                    }
                    Progress::Pulse => {
                        context.pulse.replace(Instant::now());
                        builder
                            .object::<ProgressBar>("progressbar_sync")
                            .unwrap()
                            .pulse();
                    }
                    Progress::Fraction(f) => {
                        context.pulse.take();
                        builder
                            .object::<ProgressBar>("progressbar_sync")
                            .unwrap()
                            .set_fraction(f);
                    }
                },
                Update::FileList { header, list } => {
                    let listbox = builder.object::<ListBox>("listbox_files").unwrap();
                    while let Some(child) = listbox.first_child() {
                        listbox.remove(&child);
                    }
                    for e in list {
                        let row = ActionRow::builder()
                            .title(e)
                            .use_markup(false)
                            .activatable(true)
                            .build();
                        row.connect_activated(glib::clone!(
                            #[strong]
                            operation,
                            move |a| {
                                if let Ok(idx) = usize::try_from(a.index()) {
                                    operation.send(Operation::FileActivated(idx)).unwrap();
                                }
                            }
                        ));
                        listbox.append(&row);
                    }
                    if let Some(h) = &header {
                        builder.object::<Label>("label_files").unwrap().set_text(h);
                    } else {
                        builder.object::<Label>("label_files").unwrap().set_text("");
                    }
                    builder
                        .object::<Button>("button_files_up")
                        .unwrap()
                        .set_sensitive(header.is_some());
                }
                Update::TagList { header, list } => {
                    let listbox = builder.object::<ListBox>("listbox_tags").unwrap();
                    while let Some(child) = listbox.first_child() {
                        listbox.remove(&child);
                    }
                    for e in list {
                        let row = ActionRow::builder()
                            .title(e)
                            .use_markup(false)
                            .activatable(true)
                            .build();
                        row.connect_activated(glib::clone!(
                            #[strong]
                            operation,
                            move |a| {
                                if let Ok(idx) = usize::try_from(a.index()) {
                                    operation.send(Operation::TagActivated(idx)).unwrap();
                                }
                            }
                        ));
                        listbox.append(&row);
                    }
                    if let Some(h) = &header {
                        builder.object::<Label>("label_tags").unwrap().set_text(h);
                    } else {
                        builder.object::<Label>("label_tags").unwrap().set_text("");
                    }
                    builder
                        .object::<Button>("button_tags_up")
                        .unwrap()
                        .set_sensitive(header.is_some());
                }
                Update::NowPlaying { state, tag } => {
                    match &state {
                        AudioState::Play { file, pos } | AudioState::Pause { file, pos } => {
                            builder
                                .object::<Label>("label_pos")
                                .unwrap()
                                .set_text(&format!("{}:{:02}", pos / 60, pos % 60));
                            builder
                                .object::<ProgressBar>("progressbar_playing")
                                .unwrap()
                                .set_visible(true);
                            if let Some(t) = tag {
                                let rem = t.duration.saturating_sub(*pos);
                                builder
                                    .object::<Label>("label_rem")
                                    .unwrap()
                                    .set_text(&format!("-{}:{:02}", rem / 60, rem % 60));
                                builder
                                    .object::<Label>("label_playing")
                                    .unwrap()
                                    .set_markup(&format!(
                                        "<b>{}</b>\n{} - {}",
                                        t.title, t.artist, t.album
                                    ));
                                let ratio = if t.duration == 0 {
                                    0.0
                                } else {
                                    f64::from(*pos) / f64::from(t.duration)
                                };
                                builder
                                    .object::<ProgressBar>("progressbar_playing")
                                    .unwrap()
                                    .set_fraction(ratio);
                            } else {
                                builder.object::<Label>("label_rem").unwrap().set_text("");
                                builder
                                    .object::<Label>("label_playing")
                                    .unwrap()
                                    .set_text(file);
                                builder
                                    .object::<ProgressBar>("progressbar_playing")
                                    .unwrap()
                                    .set_fraction(0.0);
                            }
                        }
                        AudioState::Stop => {
                            builder.object::<Label>("label_pos").unwrap().set_text("");
                            builder.object::<Label>("label_rem").unwrap().set_text("");
                            builder
                                .object::<Label>("label_playing")
                                .unwrap()
                                .set_text("");
                            builder
                                .object::<ProgressBar>("progressbar_playing")
                                .unwrap()
                                .set_visible(false);
                        }
                    }
                    match &state {
                        AudioState::Play { .. } => {
                            builder
                                .object::<Button>("button_stop")
                                .unwrap()
                                .set_visible(true);
                            builder
                                .object::<Button>("button_pause")
                                .unwrap()
                                .set_visible(true);
                            builder
                                .object::<Button>("button_play")
                                .unwrap()
                                .set_visible(false);
                        }
                        AudioState::Pause { .. } => {
                            builder
                                .object::<Button>("button_stop")
                                .unwrap()
                                .set_visible(true);
                            builder
                                .object::<Button>("button_pause")
                                .unwrap()
                                .set_visible(false);
                            builder
                                .object::<Button>("button_play")
                                .unwrap()
                                .set_visible(true);
                        }
                        AudioState::Stop => {
                            builder
                                .object::<Button>("button_stop")
                                .unwrap()
                                .set_visible(false);
                            builder
                                .object::<Button>("button_pause")
                                .unwrap()
                                .set_visible(false);
                            builder
                                .object::<Button>("button_play")
                                .unwrap()
                                .set_visible(false);
                        }
                    }
                }
                Update::Error(e) => {
                    builder
                        .object::<ToastOverlay>("toast_overlay")
                        .unwrap()
                        .add_toast(
                            Toast::builder()
                                .title(e.to_string())
                                .use_markup(false)
                                .build(),
                        );
                }
                Update::Quit => ret = ControlFlow::Break,
            }
        }
        ret
    }
}
