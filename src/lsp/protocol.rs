//! Mensagens JSON-RPC do LSP sobre um fluxo de bytes (N.1).
//!
//! Cada mensagem é um cabeçalho `Content-Length: N`, uma linha em branco e
//! N bytes de JSON. Os tipos do protocolo são lidos como `serde_json::Value`:
//! o editor usa poucas mensagens e o crate `lsp-types` está parado desde
//! 2024.

use serde_json::{Value, json};
use std::io::{self, BufRead, Write};

/// Maior mensagem aceita de um servidor. Diagnósticos de um projeto inteiro
/// cabem com folga; mais que isso indica um servidor com defeito.
pub const MAX_MESSAGE: usize = 64 << 20;

/// Mensagem recebida do servidor.
#[derive(Debug, Clone, PartialEq)]
pub enum Incoming {
    /// Resposta a um pedido do editor: `Err` traz o objeto `error`.
    Response {
        id: u64,
        result: Result<Value, Value>,
    },
    /// Notificação, como `textDocument/publishDiagnostics`.
    Notification { method: String, params: Value },
    /// Pedido do servidor ao editor, que precisa de resposta.
    Request {
        id: Value,
        method: String,
        params: Value,
    },
}

impl Incoming {
    fn from_value(mut value: Value) -> Option<Self> {
        let method = value
            .get("method")
            .and_then(Value::as_str)
            .map(str::to_owned);
        let params = value
            .get_mut("params")
            .map(Value::take)
            .unwrap_or(Value::Null);
        match (method, value.get("id").cloned()) {
            (Some(method), Some(id)) if !id.is_null() => Some(Self::Request { id, method, params }),
            (Some(method), _) => Some(Self::Notification { method, params }),
            (None, Some(id)) => {
                let id = id.as_u64()?;
                let result = match value.get_mut("error").map(Value::take) {
                    Some(error) if !error.is_null() => Err(error),
                    _ => Ok(value
                        .get_mut("result")
                        .map(Value::take)
                        .unwrap_or(Value::Null)),
                };
                Some(Self::Response { id, result })
            }
            (None, None) => None,
        }
    }
}

/// Lê a próxima mensagem. `Ok(None)` no fim do fluxo; mensagens que não são
/// JSON-RPC válido são puladas.
pub fn read_message(reader: &mut impl BufRead) -> io::Result<Option<Incoming>> {
    loop {
        let Some(length) = read_header(reader)? else {
            return Ok(None);
        };
        let mut body = vec![0; length];
        reader.read_exact(&mut body)?;
        if let Some(message) = serde_json::from_slice(&body)
            .ok()
            .and_then(Incoming::from_value)
        {
            return Ok(Some(message));
        }
    }
}

/// Lê o cabeçalho e devolve o tamanho do corpo.
fn read_header(reader: &mut impl BufRead) -> io::Result<Option<usize>> {
    let mut length = None;
    let mut line = String::new();
    loop {
        line.clear();
        if reader.read_line(&mut line)? == 0 {
            return Ok(None);
        }
        let line = line.trim_end_matches(['\r', '\n']);
        if line.is_empty() {
            if length.is_some() {
                break;
            }
            continue;
        }
        if let Some((name, value)) = line.split_once(':')
            && name.trim().eq_ignore_ascii_case("content-length")
        {
            length = value.trim().parse::<usize>().ok();
        }
    }
    match length {
        Some(length) if length <= MAX_MESSAGE => Ok(Some(length)),
        _ => Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "mensagem do servidor de linguagem grande demais",
        )),
    }
}

/// Mensagem pronta para escrever, com o cabeçalho.
pub fn frame(message: &Value) -> Vec<u8> {
    let body = message.to_string();
    let mut bytes = format!("Content-Length: {}\r\n\r\n", body.len()).into_bytes();
    bytes.extend_from_slice(body.as_bytes());
    bytes
}

pub fn request(id: u64, method: &str, params: Value) -> Value {
    json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": params })
}

pub fn notification(method: &str, params: Value) -> Value {
    json!({ "jsonrpc": "2.0", "method": method, "params": params })
}

pub fn response(id: Value, result: Value) -> Value {
    json!({ "jsonrpc": "2.0", "id": id, "result": result })
}

/// Escreve uma mensagem já enquadrada.
pub fn write_message(writer: &mut impl Write, message: &Value) -> io::Result<()> {
    writer.write_all(&frame(message))?;
    writer.flush()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    #[test]
    fn reads_framed_messages_in_order() {
        let mut bytes = frame(&notification("a", json!({ "x": 1 })));
        bytes.extend(b"Content-Type: application/vscode-jsonrpc; charset=utf-8\r\n");
        bytes.extend(frame(&json!({ "jsonrpc": "2.0", "id": 3, "result": "ok" })));
        bytes.extend(frame(
            &json!({ "jsonrpc": "2.0", "id": 4, "error": { "code": -1 } }),
        ));
        bytes.extend(frame(&request(7, "workspace/configuration", json!({}))));
        let mut reader = Cursor::new(bytes);
        let next = |reader: &mut Cursor<Vec<u8>>| read_message(reader).unwrap();
        assert_eq!(
            next(&mut reader),
            Some(Incoming::Notification {
                method: "a".into(),
                params: json!({ "x": 1 })
            })
        );
        assert_eq!(
            next(&mut reader),
            Some(Incoming::Response {
                id: 3,
                result: Ok(json!("ok"))
            })
        );
        assert_eq!(
            next(&mut reader),
            Some(Incoming::Response {
                id: 4,
                result: Err(json!({ "code": -1 }))
            })
        );
        assert!(matches!(
            next(&mut reader),
            Some(Incoming::Request { method, .. }) if method == "workspace/configuration"
        ));
        assert_eq!(next(&mut reader), None);
    }

    #[test]
    fn skips_invalid_bodies_and_rejects_huge_ones() {
        let mut bytes = b"Content-Length: 3\r\n\r\nxyz".to_vec();
        bytes.extend(frame(&notification("b", Value::Null)));
        let mut reader = Cursor::new(bytes);
        assert!(matches!(
            read_message(&mut reader).unwrap(),
            Some(Incoming::Notification { method, .. }) if method == "b"
        ));
        let huge = format!("Content-Length: {}\r\n\r\n", MAX_MESSAGE + 1);
        assert!(read_message(&mut Cursor::new(huge.into_bytes())).is_err());
    }
}
