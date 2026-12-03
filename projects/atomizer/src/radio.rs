//! Exchanges [`Message`]s with the other board over ESP-NOW. Also used by `atomizer_remote`.
//!
//! Messages are broadcast, so neither board needs to know the other's MAC address.

use std::sync::mpsc::{self, Receiver};

use atomizer_link::{Message, CHANNEL};
use esp_idf_svc::{
    espnow::{EspNow, PeerInfo, BROADCAST},
    eventloop::EspSystemEventLoop,
    hal::modem::Modem,
    nvs::EspDefaultNvsPartition,
    sys::{
        esp, esp_wifi_set_channel, wifi_interface_t_WIFI_IF_STA,
        wifi_second_chan_t_WIFI_SECOND_CHAN_NONE, EspError,
    },
    wifi::{ClientConfiguration, Configuration, WifiDriver},
};

pub struct Radio {
    esp_now: EspNow<'static>,
    received: Receiver<Message>,
    // ESP-NOW needs Wi-Fi running. Declared last so it is dropped last.
    _wifi: WifiDriver<'static>,
}

impl Radio {
    pub fn new(modem: Modem<'static>) -> Result<Self, EspError> {
        // Wi-Fi is started but never joins a network
        let mut wifi = WifiDriver::new(
            modem,
            EspSystemEventLoop::take()?,
            Some(EspDefaultNvsPartition::take()?),
        )?;
        wifi.set_configuration(&Configuration::Client(ClientConfiguration::default()))?;
        wifi.start()?;
        // SAFETY: plain FFI call, Wi-Fi is started
        esp!(unsafe { esp_wifi_set_channel(CHANNEL, wifi_second_chan_t_WIFI_SECOND_CHAN_NONE) })?;

        let esp_now = EspNow::take()?;
        esp_now.add_peer(PeerInfo {
            peer_addr: BROADCAST,
            ifidx: wifi_interface_t_WIFI_IF_STA,
            ..Default::default()
        })?;

        // The callback runs on the Wi-Fi task, so only hand the message over
        let (sender, received) = mpsc::channel();
        esp_now.register_recv_cb(move |_info, bytes| {
            if let Some(message) = Message::decode(bytes) {
                let _ = sender.send(message);
            }
        })?;

        Ok(Self {
            esp_now,
            received,
            _wifi: wifi,
        })
    }

    /// Failures are only logged: both boards repeat their messages anyway.
    pub fn send(&self, message: Message) {
        if let Err(e) = self.esp_now.send(BROADCAST, &message.encode()) {
            log::warn!("Radio send failed: {e}");
        }
    }

    /// Next waiting message, if any.
    pub fn receive(&self) -> Option<Message> {
        self.received.try_recv().ok()
    }
}
