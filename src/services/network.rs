use anyhow::{anyhow, Result};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use zbus::zvariant::OwnedObjectPath;
use zbus::{zvariant::Value, Connection, Proxy};

#[allow(dead_code)]
const NM_DEVICE_TYPE_WIFI: u32 = 2;
#[allow(dead_code)]
const PSK: u32 = 0x100;
const SAE: u32 = 0x400;

fn personal_auth(flags: u32) -> Option<&'static str> {
    if flags & PSK != 0 {
        Some("wpa-psk")
    } else if flags & SAE != 0 {
        Some("sae")
    } else {
        None
    }
}

pub enum Join {
    Requested,
    NeedsPassword,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WifiNetwork {
    pub ssid: String,
    pub strength: u8,
    pub secure: bool,
    pub personal: Option<String>,
    pub connected: bool,
    pub path: String,
}

#[derive(Clone)]
#[allow(dead_code)]
pub struct NetworkService {
    connection: Option<Connection>,
}

impl NetworkService {
    #[allow(dead_code)]
    pub async fn new() -> Result<Self> {
        let connection = Connection::system().await?;
        Ok(Self {
            connection: Some(connection),
        })
    }

    #[allow(dead_code)]
    pub fn new_stub() -> Self {
        Self { connection: None }
    }

    async fn manager(&self) -> Result<Proxy<'_>> {
        let connection = self
            .connection
            .as_ref()
            .ok_or_else(|| anyhow!("No D-Bus connection"))?;
        Ok(Proxy::new(
            connection,
            "org.freedesktop.NetworkManager",
            "/org/freedesktop/NetworkManager",
            "org.freedesktop.NetworkManager",
        )
        .await?)
    }

    pub async fn wifi_enabled(&self) -> Result<bool> {
        Ok(self
            .manager()
            .await?
            .get_property("WirelessEnabled")
            .await?)
    }

    pub async fn set_wifi_enabled(&self, enabled: bool) -> Result<bool> {
        let manager = self.manager().await?;
        manager.set_property("WirelessEnabled", enabled).await?;
        self.wifi_enabled().await
    }

    #[allow(dead_code)]
    pub async fn get_wifi_networks(&self) -> Result<Vec<WifiNetwork>> {
        let connection = self
            .connection
            .as_ref()
            .ok_or_else(|| anyhow!("No D-Bus connection"))?;

        if !self.wifi_enabled().await? {
            return Ok(Vec::new());
        }
        let mut networks = Vec::new();

        // Find WiFi device and get access points
        if let Some((device_path, wifi_proxy, _active_ssid)) =
            self.find_wifi_device(connection).await?
        {
            let active_ssid = self.get_active_ssid(connection, &device_path).await;

            // NetworkManager keeps its own cache fresh. Opening the page
            // must not force a new radio scan on every refresh.
            let aps: Vec<zbus::zvariant::OwnedObjectPath> = wifi_proxy
                .call_method("GetAccessPoints", &())
                .await?
                .body()
                .deserialize()?;

            let mut ssid_map: HashMap<String, WifiNetwork> = HashMap::new();

            for ap_path in aps {
                if let Ok(network) =
                    Self::parse_access_point(connection, &ap_path, &active_ssid).await
                {
                    if !network.ssid.is_empty() {
                        ssid_map
                            .entry(network.ssid.clone())
                            .and_modify(|e| {
                                if (network.connected, network.secure, network.strength)
                                    > (e.connected, e.secure, e.strength)
                                {
                                    *e = network.clone();
                                }
                            })
                            .or_insert(network);
                    }
                }
            }

            networks.extend(ssid_map.into_values());
        }

        networks.sort_by(|a, b| {
            b.connected
                .cmp(&a.connected)
                .then(b.strength.cmp(&a.strength))
                .then(a.ssid.cmp(&b.ssid))
        });
        Ok(networks)
    }

    #[allow(dead_code)]
    pub async fn get_connected_network(&self) -> Result<Option<WifiNetwork>> {
        if !self.wifi_enabled().await? {
            return Ok(None);
        }
        let connection = self
            .connection
            .as_ref()
            .ok_or_else(|| anyhow!("No D-Bus connection"))?;
        let Some((_, wifi, active_ssid)) = self.find_wifi_device(connection).await? else {
            return Ok(None);
        };
        let path: zbus::zvariant::OwnedObjectPath = wifi.get_property("ActiveAccessPoint").await?;
        if path.as_str() == "/" {
            return Ok(None);
        }
        Ok(Some(
            Self::parse_access_point(connection, &path, &active_ssid).await?,
        ))
    }

    #[allow(dead_code)]
    // Run in the popup's worker runtime. A new passphrase goes directly
    // to NetworkManager, never through the daemon, CLI arguments or logs.
    pub async fn join(&self, chosen: &WifiNetwork, password: Option<&str>) -> Result<Join> {
        let connection = self
            .connection
            .as_ref()
            .ok_or_else(|| anyhow!("NetworkManager unavailable"))?;
        let (device, wifi, _) = self
            .find_wifi_device(connection)
            .await?
            .ok_or_else(|| anyhow!("No Wi-Fi device found"))?;
        let aps: Vec<OwnedObjectPath> = wifi
            .call_method("GetAccessPoints", &())
            .await?
            .body()
            .deserialize()?;
        let path = aps
            .into_iter()
            .find(|p| p.as_str() == chosen.path)
            .ok_or_else(|| anyhow!("The access point has disappeared. Select a network again."))?;
        let live = Self::parse_access_point(connection, &path, &None).await?;
        anyhow::ensure!(
            live.ssid == chosen.ssid
                && live.secure == chosen.secure
                && live.personal == chosen.personal,
            "The network changed. Select it again."
        );
        let manager = self.manager().await?;
        if password.is_none() {
            if let Some(profile) = self.saved_profile(connection, chosen).await? {
                manager
                    .call_method("ActivateConnection", &(profile, &device, &path))
                    .await?;
                return Ok(Join::Requested);
            }
        }
        let mut settings: HashMap<&str, HashMap<&str, Value>> = HashMap::new();
        if chosen.secure {
            let auth = chosen
                .personal
                .as_deref()
                .ok_or_else(|| anyhow!("Use Wi-Fi Settings to set up this network."))?;
            let Some(secret) = password else {
                return Ok(Join::NeedsPassword);
            };
            settings.insert(
                "802-11-wireless-security",
                HashMap::from([
                    ("key-mgmt", Value::from(auth)),
                    ("psk", Value::from(secret)),
                ]),
            );
        }
        // The AP object supplies the SSID and radio details. Do not pass on
        // errors containing the connection settings.
        manager
            .call_method("AddAndActivateConnection", &(settings, &device, &path))
            .await
            .map_err(|_| {
                anyhow!("Unable to add this connection. Check the password or open Wi-Fi Settings.")
            })?;
        Ok(Join::Requested)
    }

    pub async fn disconnect_network(&self) -> Result<()> {
        let connection = self
            .connection
            .as_ref()
            .ok_or_else(|| anyhow!("No D-Bus connection"))?;

        let nm_proxy = Proxy::new(
            connection,
            "org.freedesktop.NetworkManager",
            "/org/freedesktop/NetworkManager",
            "org.freedesktop.NetworkManager",
        )
        .await?;

        let devices: Vec<zbus::zvariant::OwnedObjectPath> = nm_proxy
            .call_method("GetDevices", &())
            .await?
            .body()
            .deserialize()?;

        for device_path in devices {
            if let Ok(device_type) = Self::get_device_type(connection, &device_path).await {
                if device_type == NM_DEVICE_TYPE_WIFI {
                    let device_iface = Proxy::new(
                        connection,
                        "org.freedesktop.NetworkManager",
                        device_path,
                        "org.freedesktop.NetworkManager.Device",
                    )
                    .await?;

                    let _: () = device_iface
                        .call_method("Disconnect", &())
                        .await?
                        .body()
                        .deserialize()?;
                    return Ok(());
                }
            }
        }

        Err(anyhow!("No WiFi device found to disconnect"))
    }

    // Helper methods
    async fn find_wifi_device(
        &self,
        connection: &Connection,
    ) -> Result<Option<(zbus::zvariant::OwnedObjectPath, Proxy<'_>, Option<String>)>> {
        let nm_proxy = Proxy::new(
            connection,
            "org.freedesktop.NetworkManager",
            "/org/freedesktop/NetworkManager",
            "org.freedesktop.NetworkManager",
        )
        .await?;

        let devices: Vec<zbus::zvariant::OwnedObjectPath> = nm_proxy
            .call_method("GetDevices", &())
            .await?
            .body()
            .deserialize()?;

        for device_path in devices {
            if let Ok(device_type) = Self::get_device_type(connection, &device_path).await {
                if device_type == NM_DEVICE_TYPE_WIFI {
                    let wifi_proxy = Proxy::new(
                        connection,
                        "org.freedesktop.NetworkManager",
                        device_path.clone(),
                        "org.freedesktop.NetworkManager.Device.Wireless",
                    )
                    .await?;

                    let active_ssid = self.get_active_ssid(connection, &device_path).await;
                    return Ok(Some((device_path, wifi_proxy, active_ssid)));
                }
            }
        }

        Ok(None)
    }

    async fn get_device_type(
        connection: &Connection,
        device_path: &zbus::zvariant::OwnedObjectPath,
    ) -> Result<u32> {
        let proxy = Proxy::new(
            connection,
            "org.freedesktop.NetworkManager",
            device_path,
            "org.freedesktop.DBus.Properties",
        )
        .await?;

        let result: u32 = proxy
            .call_method(
                "Get",
                &("org.freedesktop.NetworkManager.Device", "DeviceType"),
            )
            .await?
            .body()
            .deserialize::<Value>()?
            .try_into()?;

        Ok(result)
    }

    async fn get_active_ssid(
        &self,
        connection: &Connection,
        device_path: &zbus::zvariant::OwnedObjectPath,
    ) -> Option<String> {
        let device_proxy = Proxy::new(
            connection,
            "org.freedesktop.NetworkManager",
            device_path,
            "org.freedesktop.DBus.Properties",
        )
        .await
        .ok()?;

        let active_conn_path: Option<zbus::zvariant::OwnedObjectPath> = device_proxy
            .call_method(
                "Get",
                &("org.freedesktop.NetworkManager.Device", "ActiveConnection"),
            )
            .await
            .ok()?
            .body()
            .deserialize::<Value>()
            .ok()?
            .try_into()
            .ok();

        if let Some(conn_path) = active_conn_path {
            if conn_path.as_str() != "/" {
                let conn_proxy = Proxy::new(
                    connection,
                    "org.freedesktop.NetworkManager",
                    conn_path,
                    "org.freedesktop.DBus.Properties",
                )
                .await
                .ok()?;

                if let Ok(ap_path) = conn_proxy
                    .call_method(
                        "Get",
                        &(
                            "org.freedesktop.NetworkManager.Connection.Active",
                            "SpecificObject",
                        ),
                    )
                    .await
                {
                    if let Some(ap_path_val) = ap_path
                        .body()
                        .deserialize::<Value>()
                        .ok()
                        .and_then(|v| v.try_into().ok())
                    {
                        let ap_path_val: zbus::zvariant::OwnedObjectPath = ap_path_val;
                        if ap_path_val.as_str() != "/" {
                            return Self::get_ap_ssid(connection, &ap_path_val).await.ok();
                        }
                    }
                }
            }
        }

        None
    }

    async fn get_ap_ssid(
        connection: &Connection,
        ap_path: &zbus::zvariant::OwnedObjectPath,
    ) -> Result<String> {
        let ap_proxy = Proxy::new(
            connection,
            "org.freedesktop.NetworkManager",
            ap_path,
            "org.freedesktop.DBus.Properties",
        )
        .await?;

        let ssid_bytes: Vec<u8> = ap_proxy
            .call_method(
                "Get",
                &("org.freedesktop.NetworkManager.AccessPoint", "Ssid"),
            )
            .await?
            .body()
            .deserialize::<Value>()?
            .try_into()?;

        Ok(String::from_utf8_lossy(&ssid_bytes).to_string())
    }

    async fn parse_access_point(
        connection: &Connection,
        ap_path: &zbus::zvariant::OwnedObjectPath,
        active_ssid: &Option<String>,
    ) -> Result<WifiNetwork> {
        let ap_proxy = Proxy::new(
            connection,
            "org.freedesktop.NetworkManager",
            ap_path,
            "org.freedesktop.DBus.Properties",
        )
        .await?;

        let ssid_bytes: Vec<u8> = ap_proxy
            .call_method(
                "Get",
                &("org.freedesktop.NetworkManager.AccessPoint", "Ssid"),
            )
            .await?
            .body()
            .deserialize::<Value>()?
            .try_into()?;

        let ssid = String::from_utf8_lossy(&ssid_bytes).to_string();

        let strength: u8 = ap_proxy
            .call_method(
                "Get",
                &("org.freedesktop.NetworkManager.AccessPoint", "Strength"),
            )
            .await?
            .body()
            .deserialize::<Value>()?
            .try_into()?;

        let flags: u32 = ap_proxy
            .call_method(
                "Get",
                &("org.freedesktop.NetworkManager.AccessPoint", "Flags"),
            )
            .await?
            .body()
            .deserialize::<Value>()?
            .try_into()?;

        let wpa_flags: u32 = ap_proxy
            .call_method(
                "Get",
                &("org.freedesktop.NetworkManager.AccessPoint", "WpaFlags"),
            )
            .await?
            .body()
            .deserialize::<Value>()?
            .try_into()?;

        let rsn_flags: u32 = ap_proxy
            .call_method(
                "Get",
                &("org.freedesktop.NetworkManager.AccessPoint", "RsnFlags"),
            )
            .await?
            .body()
            .deserialize::<Value>()?
            .try_into()?;

        let secure = flags & 0x1 != 0 || wpa_flags != 0 || rsn_flags != 0;
        let connected = active_ssid.as_ref() == Some(&ssid);

        Ok(WifiNetwork {
            ssid,
            strength,
            secure,
            personal: personal_auth(wpa_flags | rsn_flags).map(String::from),
            connected,
            path: ap_path.to_string(),
        })
    }

    async fn saved_profile(
        &self,
        connection: &Connection,
        selected: &WifiNetwork,
    ) -> Result<Option<OwnedObjectPath>> {
        let settings_proxy = Proxy::new(
            connection,
            "org.freedesktop.NetworkManager",
            "/org/freedesktop/NetworkManager/Settings",
            "org.freedesktop.NetworkManager.Settings",
        )
        .await?;

        let conns: Vec<zbus::zvariant::OwnedObjectPath> = settings_proxy
            .call_method("ListConnections", &())
            .await?
            .body()
            .deserialize()?;

        for conn_path in &conns {
            let conn_proxy = Proxy::new(
                connection,
                "org.freedesktop.NetworkManager",
                conn_path.clone(),
                "org.freedesktop.NetworkManager.Settings.Connection",
            )
            .await?;

            if let Ok(settings) = conn_proxy.call_method("GetSettings", &()).await {
                if let Ok(map) = settings
                    .body()
                    .deserialize::<HashMap<String, HashMap<String, Value>>>()
                {
                    let saved_ssid = map.get("802-11-wireless").and_then(|wifi| wifi.get("ssid"));
                    if let Some(value) = saved_ssid {
                        let bytes: std::result::Result<Vec<u8>, _> = value.try_clone()?.try_into();
                        if matches!(bytes.as_deref(), Ok(saved) if saved == selected.ssid.as_bytes())
                        {
                            anyhow::ensure!(
                                map.contains_key("802-11-wireless-security") == selected.secure,
                                "Security differs from the saved profile. Open Wi-Fi Settings."
                            );
                            return Ok(Some(conn_path.clone()));
                        }
                    }
                }
            }
        }

        Ok(None)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn auth_types() {
        assert_eq!(personal_auth(0x200), None);
        assert_eq!(personal_auth(0), None);
        assert_eq!(personal_auth(0x400), Some("sae"));
        assert_eq!(personal_auth(0x500), Some("wpa-psk"));
    }
}
