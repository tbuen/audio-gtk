use std::sync::mpsc::{Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::thread::{Builder, JoinHandle};
use std::time::Duration;

use backend::{Backend, Event};
use log::{debug, info, warn};

use crate::operation::Operation;
use crate::update::Update;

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
                    Operation::BackendStart => {
                        warn!("received BackendStart while already running");
                    }
                    Operation::BackendStop => break,
                    Operation::VolumeUp => {
                        backend.set_volume(5, 1);
                    }
                    Operation::VolumeDown => {
                        backend.set_volume(5, -1);
                    }
                    Operation::SyncFiles => backend.sync_files(),
                }
            }

            if let Ok(evt) = receiver.recv_timeout(Duration::from_millis(10)) {
                match evt {
                    Event::Connected => update.send(Update::Connected).unwrap(),
                    Event::Disconnected => {
                        update.send(Update::Volume(None)).unwrap();
                        update.send(Update::Disconnected).unwrap();
                    }
                    Event::Volume(vol) => {
                        data.lock().unwrap().volume = vol;
                        update.send(Update::Volume(Some(vol))).unwrap();
                    }
                    _ => info!("received {evt:?}"),
                }
            }
        }
        update.send(Update::Quit).unwrap();
    }
}

impl Drop for Model {
    fn drop(&mut self) {
        self.handle.take().unwrap().join().unwrap();
    }
}
