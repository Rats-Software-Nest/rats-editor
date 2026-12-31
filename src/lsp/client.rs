//! Conexão com um servidor de linguagem (N.1).
//!
//! A leitura e a escrita rodam em threads próprias: o laço da interface só
//! enfileira mensagens e consome as que chegaram, sem nunca esperar o
//! servidor. Cada mensagem recebida acorda o laço pelo canal do
//! `rats-runtime`, quando há um.

use super::protocol::{self, Incoming};
use serde_json::Value;
use std::{
    io::{BufReader, Read, Write},
    sync::{
        Arc, Mutex,
        mpsc::{self, Receiver, Sender, SyncSender, TryRecvError},
    },
    thread,
};

/// Canal que acorda o laço da interface. Fica vazio até o frontend existir.
#[derive(Debug, Clone, Default)]
pub struct Waker(Arc<Mutex<Option<SyncSender<()>>>>);

impl Waker {
    pub fn set(&self, sender: SyncSender<()>) {
        if let Ok(mut slot) = self.0.lock() {
            *slot = Some(sender);
        }
    }

    fn wake(&self) {
        if let Ok(slot) = self.0.lock()
            && let Some(sender) = slot.as_ref()
        {
            // Fila cheia: o laço já tem o que acordar.
            let _ = sender.try_send(());
        }
    }
}

/// O que chega da conexão.
#[derive(Debug, Clone, PartialEq)]
pub enum Event {
    Message(Incoming),
    /// O servidor fechou a saída ou mandou dados inválidos.
    Closed,
}

/// Conexão JSON-RPC com um servidor.
#[derive(Debug)]
pub struct Connection {
    outgoing: Sender<Vec<u8>>,
    events: Receiver<Event>,
    next_id: u64,
    closed: bool,
}

impl Connection {
    pub fn new(
        reader: impl Read + Send + 'static,
        writer: impl Write + Send + 'static,
        waker: Waker,
    ) -> Self {
        let (outgoing, queue) = mpsc::channel::<Vec<u8>>();
        let (sender, events) = mpsc::channel();
        thread::Builder::new()
            .name("rte-lsp-escrita".into())
            .spawn(move || {
                let mut writer = writer;
                for bytes in queue {
                    if writer
                        .write_all(&bytes)
                        .and_then(|()| writer.flush())
                        .is_err()
                    {
                        break;
                    }
                }
            })
            .expect("thread de escrita do LSP");
        thread::Builder::new()
            .name("rte-lsp-leitura".into())
            .spawn(move || {
                let mut reader = BufReader::new(reader);
                loop {
                    let event = match protocol::read_message(&mut reader) {
                        Ok(Some(message)) => Event::Message(message),
                        Ok(None) | Err(_) => Event::Closed,
                    };
                    let closed = event == Event::Closed;
                    if sender.send(event).is_err() {
                        break;
                    }
                    waker.wake();
                    if closed {
                        break;
                    }
                }
            })
            .expect("thread de leitura do LSP");
        Self {
            outgoing,
            events,
            next_id: 0,
            closed: false,
        }
    }

    /// Envia um pedido e devolve o id da resposta esperada.
    pub fn request(&mut self, method: &str, params: Value) -> u64 {
        self.next_id += 1;
        self.send(&protocol::request(self.next_id, method, params));
        self.next_id
    }

    pub fn notify(&mut self, method: &str, params: Value) {
        self.send(&protocol::notification(method, params));
    }

    pub fn respond(&mut self, id: Value, result: Value) {
        self.send(&protocol::response(id, result));
    }

    fn send(&mut self, message: &Value) {
        if self.outgoing.send(protocol::frame(message)).is_err() {
            self.closed = true;
        }
    }

    /// Próximo evento já recebido, sem esperar.
    pub fn try_next(&mut self) -> Option<Event> {
        if self.closed {
            return None;
        }
        match self.events.try_recv() {
            Ok(Event::Closed) | Err(TryRecvError::Disconnected) => {
                self.closed = true;
                Some(Event::Closed)
            }
            Ok(event) => Some(event),
            Err(TryRecvError::Empty) => None,
        }
    }

    pub fn is_closed(&self) -> bool {
        self.closed
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::{io::pipe, time::Duration};

    #[test]
    fn exchanges_messages_through_pipes() {
        let (to_server_read, to_server_write) = pipe().unwrap();
        let (from_server_read, mut from_server_write) = pipe().unwrap();
        let (wake_sender, wake) = mpsc::sync_channel(4);
        let waker = Waker::default();
        waker.set(wake_sender);
        let mut connection = Connection::new(from_server_read, to_server_write, waker);
        let id = connection.request("initialize", json!({}));
        let mut server = BufReader::new(to_server_read);
        let received = protocol::read_message(&mut server).unwrap().unwrap();
        assert!(matches!(received, Incoming::Request { ref method, .. } if method == "initialize"));
        protocol::write_message(
            &mut from_server_write,
            &json!({ "jsonrpc": "2.0", "id": id, "result": {} }),
        )
        .unwrap();
        wake.recv_timeout(Duration::from_secs(5)).unwrap();
        assert_eq!(
            connection.try_next(),
            Some(Event::Message(Incoming::Response {
                id,
                result: Ok(json!({}))
            }))
        );
        drop(from_server_write);
        wake.recv_timeout(Duration::from_secs(5)).unwrap();
        assert_eq!(connection.try_next(), Some(Event::Closed));
        assert!(connection.is_closed());
        assert_eq!(connection.try_next(), None);
    }
}
