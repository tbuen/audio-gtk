use std::path::PathBuf;
use std::sync::mpsc::{Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::thread::{Builder, JoinHandle};
use std::time::Duration;

use backend::{
    AudioState, Backend, ChangeDirection, Event, FileSync, FileViewContent, TagSync, TagViewContent,
};
use log::{debug, info, warn};

use crate::operation::Operation;
use crate::update::{Progress, Update};

#[cfg(not(debug_assertions))]
use directories::ProjectDirs;

#[cfg(debug_assertions)]
use std::str::FromStr;

#[cfg(debug_assertions)]
use directories as _;

pub struct Model {
    handle: Option<JoinHandle<()>>,
    _data: Arc<Mutex<Data>>,
}

#[derive(Default)]
struct Data {
    volume: i32, // TODO: not needed?!
}

impl Model {
    pub fn new(operation: Receiver<Operation>, update: Sender<Update>) -> Self {
        let data = Arc::new(Mutex::new(Data::default()));
        let data_thread = data.clone();
        Self {
            handle: Some(
                Builder::new()
                    .name("model".into())
                    .spawn(move || Self::thread(data_thread, operation, update))
                    .unwrap(),
            ),
            _data: data,
        }
    }

    fn thread(data: Arc<Mutex<Data>>, operation: Receiver<Operation>, update: Sender<Update>) {
        if let Ok(Operation::BackendStart) = operation.recv() {
            Self::run(data, operation, update);
        }
        debug!("exit model thread");
    }

    #[allow(clippy::too_many_lines)]
    fn run(data: Arc<Mutex<Data>>, operation: Receiver<Operation>, update: Sender<Update>) {
        let cache_dir = Self::cache_dir();
        let backend = Backend::new(cache_dir.as_deref());
        let receiver = backend.receiver().unwrap();

        Self::update_filelist(&backend, &update);
        Self::update_taglist(&backend, &update);

        loop {
            if let Ok(op) = operation.recv_timeout(Duration::from_millis(10)) {
                match op {
                    Operation::BackendStart => warn!("received BackendStart while already running"),
                    Operation::BackendStop => break,
                    Operation::VolumeUp => backend.set_volume(5, 1),
                    Operation::VolumeDown => backend.set_volume(5, -1),
                    Operation::SyncFiles => backend.sync_files(),
                    Operation::SyncTags => backend.sync_tags(),
                    Operation::FileGoUp => {
                        if backend.fileview_change(ChangeDirection::ToParent).is_ok() {
                            Self::update_filelist(&backend, &update);
                        }
                    }
                    Operation::FileActivated(idx) => {
                        let content = backend.fileview_content();
                        match content {
                            FileViewContent::Folders(folders) => {
                                if let Some(f) = folders.get(idx)
                                    && backend.fileview_change(ChangeDirection::ToChild(f)).is_ok()
                                {
                                    Self::update_filelist(&backend, &update);
                                }
                            }
                            FileViewContent::Files { tracks, .. } => {
                                if let Some(t) = tracks.get(idx) {
                                    backend.play_track(t.file.clone());
                                }
                            }
                        }
                    }
                    Operation::TagGoUp => {
                        if backend.tagview_change(ChangeDirection::ToParent).is_ok() {
                            Self::update_taglist(&backend, &update);
                        }
                    }
                    Operation::TagActivated(idx) => {
                        let content = backend.tagview_content();
                        match content {
                            TagViewContent::Genres(list)
                            | TagViewContent::Artists(list)
                            | TagViewContent::Albums(list) => {
                                if let Some(e) = list.get(idx)
                                    && backend.tagview_change(ChangeDirection::ToChild(e)).is_ok()
                                {
                                    Self::update_taglist(&backend, &update);
                                }
                            }
                            TagViewContent::Tracks(tracks) => {
                                if let Some(t) = tracks.get(idx) {
                                    backend.play_track(t.file.clone());
                                }
                            }
                        }
                    }
                    Operation::Stop => backend.stop(),
                    Operation::Play | Operation::Pause => backend.pause(),
                }
            }

            if let Ok(evt) = receiver.recv_timeout(Duration::from_millis(10)) {
                match evt {
                    Event::Connected => {
                        update.send(Update::Connected).unwrap();
                        update.send(Update::FileSync(true)).unwrap();
                        update
                            .send(Update::TagSync(backend.fileview_synced()))
                            .unwrap();
                    }
                    Event::Disconnected => {
                        update.send(Update::Volume(None)).unwrap();
                        update.send(Update::Progress(Progress::None)).unwrap();
                        update.send(Update::FileSync(false)).unwrap();
                        update.send(Update::TagSync(false)).unwrap();
                        update.send(Update::Disconnected).unwrap();
                    }
                    Event::Volume(vol) => {
                        data.lock().unwrap().volume = vol;
                        update.send(Update::Volume(Some(vol))).unwrap();
                    }
                    Event::FileSync(f) => match f {
                        FileSync::Started => {
                            update.send(Update::Progress(Progress::Pulse)).unwrap();
                            update.send(Update::FileSync(false)).unwrap();
                            update.send(Update::TagSync(false)).unwrap();
                        }
                        FileSync::Completed => {
                            update.send(Update::Progress(Progress::None)).unwrap();
                            update.send(Update::FileSync(true)).unwrap();
                            update
                                .send(Update::TagSync(backend.fileview_synced()))
                                .unwrap();
                            Self::update_filelist(&backend, &update);
                        }
                        FileSync::Aborted => {
                            update.send(Update::Progress(Progress::None)).unwrap();
                            update.send(Update::FileSync(true)).unwrap();
                            update
                                .send(Update::TagSync(backend.fileview_synced()))
                                .unwrap();
                        }
                    },
                    Event::TagSync(t) => match t {
                        TagSync::Started => {
                            update
                                .send(Update::Progress(Progress::Fraction(0.0)))
                                .unwrap();
                            update.send(Update::FileSync(false)).unwrap();
                            update.send(Update::TagSync(false)).unwrap();
                        }
                        TagSync::Step(n, t) => {
                            update
                                .send(Update::Progress(Progress::Fraction(
                                    f64::from(n) / f64::from(t),
                                )))
                                .unwrap();
                        }
                        TagSync::Completed => {
                            update.send(Update::Progress(Progress::None)).unwrap();
                            update.send(Update::FileSync(true)).unwrap();
                            update.send(Update::TagSync(true)).unwrap();
                            Self::update_taglist(&backend, &update);
                        }
                        TagSync::Aborted => {
                            update.send(Update::Progress(Progress::None)).unwrap();
                            update.send(Update::FileSync(true)).unwrap();
                            update.send(Update::TagSync(true)).unwrap();
                        }
                    },
                    Event::AudioState(state) => {
                        let tag = match &state {
                            AudioState::Stop => None,
                            AudioState::Pause { file, .. } | AudioState::Play { file, .. } => {
                                backend.tag(file)
                            }
                        };
                        update.send(Update::NowPlaying { state, tag }).unwrap();
                    }
                    Event::Error(e) => update.send(Update::Error(e)).unwrap(),
                    _ => info!("received {evt:?}"),
                }
            }
        }
        update.send(Update::Quit).unwrap();
    }

    fn update_filelist(backend: &Backend, update: &Sender<Update>) {
        let mut current = backend.fileview_current();
        let header = if current.is_empty() {
            None
        } else {
            Some(current.pop().unwrap())
        };
        let content = backend.fileview_content();
        match content {
            FileViewContent::Folders(list) => {
                update.send(Update::FileList { header, list }).unwrap();
            }
            FileViewContent::Files { tracks, .. } => {
                let list = tracks.iter().map(ToString::to_string).collect();
                update.send(Update::FileList { header, list }).unwrap();
            }
        }
    }

    fn update_taglist(backend: &Backend, update: &Sender<Update>) {
        let mut current = backend.tagview_current();
        let header = if current.is_empty() {
            None
        } else {
            Some(current.pop().unwrap())
        };
        let content = backend.tagview_content();
        match content {
            TagViewContent::Genres(list)
            | TagViewContent::Artists(list)
            | TagViewContent::Albums(list) => {
                update.send(Update::TagList { header, list }).unwrap();
            }
            TagViewContent::Tracks(tracks) => {
                let list = tracks.iter().map(ToString::to_string).collect();
                update.send(Update::TagList { header, list }).unwrap();
            }
        }
    }

    #[cfg(not(debug_assertions))]
    fn cache_dir() -> Option<PathBuf> {
        if let Some(proj_dirs) = ProjectDirs::from("", "", env!("CARGO_PKG_NAME")) {
            Some(proj_dirs.cache_dir().to_path_buf())
        } else {
            None
        }
    }

    #[cfg(debug_assertions)]
    #[allow(clippy::unnecessary_wraps)]
    fn cache_dir() -> Option<PathBuf> {
        Some(PathBuf::from_str("cache").unwrap())
    }
}

impl Drop for Model {
    fn drop(&mut self) {
        self.handle.take().unwrap().join().unwrap();
    }
}
