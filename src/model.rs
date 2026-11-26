use std::sync::mpsc::{Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::thread::{Builder, JoinHandle};
use std::time::Duration;

use backend::{Backend, ChangeDirection, Event, FileSync, FileViewContent, TagSync};
use log::{debug, info, warn};

use crate::operation::Operation;
use crate::update::{Progress, Update};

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

    fn run(data: Arc<Mutex<Data>>, operation: Receiver<Operation>, update: Sender<Update>) {
        let backend = Backend::new(None);
        let receiver = backend.receiver().unwrap();

        loop {
            if let Ok(op) = operation.recv_timeout(Duration::from_millis(10)) {
                match op {
                    Operation::BackendStart => warn!("received BackendStart while already running"),
                    Operation::BackendStop => break,
                    Operation::VolumeUp => backend.set_volume(5, 1),
                    Operation::VolumeDown => backend.set_volume(5, -1),
                    Operation::SyncFiles => backend.sync_files(),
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
                            FileViewContent::Files { .. } => {
                                todo!()
                            }
                        }
                    }
                }
            }

            if let Ok(evt) = receiver.recv_timeout(Duration::from_millis(10)) {
                match evt {
                    Event::Connected => update.send(Update::Connected).unwrap(),
                    Event::Disconnected => {
                        update.send(Update::Volume(None)).unwrap();
                        update.send(Update::Progress(Progress::None)).unwrap();
                        update.send(Update::Disconnected).unwrap();
                    }
                    Event::Volume(vol) => {
                        data.lock().unwrap().volume = vol;
                        update.send(Update::Volume(Some(vol))).unwrap();
                    }
                    Event::FileSync(f) => match f {
                        FileSync::Started => {
                            update.send(Update::Progress(Progress::Pulse)).unwrap();
                        }
                        FileSync::Completed => {
                            update.send(Update::Progress(Progress::None)).unwrap();
                            Self::update_filelist(&backend, &update);
                        }
                        FileSync::Aborted => {
                            update.send(Update::Progress(Progress::None)).unwrap();
                        }
                    },
                    Event::TagSync(t) => match t {
                        TagSync::Started => {
                            update
                                .send(Update::Progress(Progress::Fraction(0.0)))
                                .unwrap();
                        }
                        TagSync::Step(n, t) => {
                            update
                                .send(Update::Progress(Progress::Fraction(
                                    f64::from(n) / f64::from(t),
                                )))
                                .unwrap();
                        }
                        TagSync::Completed | TagSync::Aborted => {
                            update.send(Update::Progress(Progress::None)).unwrap();
                        }
                    },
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
}

impl Drop for Model {
    fn drop(&mut self) {
        self.handle.take().unwrap().join().unwrap();
    }
}
