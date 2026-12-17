use anyhow::{ensure, Context, Result};
use serde::{de::DeserializeOwned, Deserialize, Serialize};
use serde_json::Value;
use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;

/// Default socket path for the device daemon
pub fn default_socket_path() -> Result<PathBuf> {
    let runtime =
        PathBuf::from(std::env::var_os("XDG_RUNTIME_DIR").context("XDG_RUNTIME_DIR is not set")?);
    ensure!(runtime.is_absolute(), "XDG_RUNTIME_DIR must be absolute");
    let metadata = runtime
        .metadata()
        .context("Read XDG_RUNTIME_DIR metadata")?;
    ensure!(
        metadata.is_dir() && metadata.permissions().mode() & 0o077 == 0,
        "XDG_RUNTIME_DIR must be a private directory"
    );
    Ok(runtime.join("quick-settings-deviced.sock"))
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BluetoothDevice {
    pub name: String,
    pub mac: String,
    pub connected: bool,
    pub paired: bool,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Radio {
    Wifi,
    Bluetooth,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(tag = "cmd", rename_all = "snake_case")]
pub enum DaemonRequest {
    Ping,
    RadioEnabled { radio: Radio },
    SetRadio { radio: Radio, enabled: bool },
    WifiList,
    WifiConnected,
    WifiDisconnect,
    BluetoothList,
    BluetoothConnected,
    BluetoothConnect { mac: String },
    BluetoothDisconnect { mac: String },
    AudioOutputs,
    AudioSetDefault { id: String },
}

#[derive(Debug, Serialize, Deserialize)]
pub struct DaemonResponse<T> {
    pub ok: bool,
    pub data: Option<T>,
    pub error: Option<String>,
}

impl<T> DaemonResponse<T> {
    #[allow(dead_code)]
    pub fn ok(data: T) -> Self {
        Self {
            ok: true,
            data: Some(data),
            error: None,
        }
    }

    #[allow(dead_code)]
    pub fn err(msg: impl Into<String>) -> Self {
        Self {
            ok: false,
            data: None,
            error: Some(msg.into()),
        }
    }
}

impl DaemonResponse<Value> {
    pub fn decode<T: DeserializeOwned>(self) -> Result<T> {
        if self.ok {
            // A successful query can return JSON null, for example with no connected device.
            Ok(serde_json::from_value(self.data.unwrap_or(Value::Null))?)
        } else {
            Err(anyhow::anyhow!(self
                .error
                .unwrap_or_else(|| "unknown error".into())))
        }
    }
}
