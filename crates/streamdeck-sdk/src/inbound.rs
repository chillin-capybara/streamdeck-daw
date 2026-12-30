use serde::Deserialize;
use serde_json::Value;

/// Position of an action on the device.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
pub struct Coordinates {
    pub column: u8,
    pub row: u8,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
pub enum ControllerKind {
    Keypad,
    Encoder,
}

/// Common envelope of action events.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct ActionEvent<P> {
    pub action: String,
    pub context: String,
    pub device: String,
    pub payload: P,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppearPayload {
    pub controller: Option<ControllerKind>,
    pub coordinates: Option<Coordinates>,
    #[serde(default)]
    pub settings: Value,
    #[serde(default)]
    pub is_in_multi_action: bool,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct KeyPayload {
    pub coordinates: Option<Coordinates>,
    #[serde(default)]
    pub settings: Value,
    pub state: Option<u8>,
    #[serde(default)]
    pub is_in_multi_action: bool,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DialRotatePayload {
    pub coordinates: Option<Coordinates>,
    pub ticks: i32,
    #[serde(default)]
    pub pressed: bool,
    #[serde(default)]
    pub settings: Value,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DialPayload {
    pub coordinates: Option<Coordinates>,
    #[serde(default)]
    pub settings: Value,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TouchTapPayload {
    pub coordinates: Option<Coordinates>,
    pub tap_pos: Option<[i32; 2]>,
    #[serde(default)]
    pub hold: bool,
    #[serde(default)]
    pub settings: Value,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DeviceEvent {
    pub device: String,
    #[serde(default)]
    pub device_info: Value,
}

/// Events sent by the Stream Deck app (the ones this plugin uses).
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(tag = "event", rename_all = "camelCase")]
pub enum Inbound {
    WillAppear(ActionEvent<AppearPayload>),
    WillDisappear(ActionEvent<AppearPayload>),
    KeyDown(ActionEvent<KeyPayload>),
    KeyUp(ActionEvent<KeyPayload>),
    DialRotate(ActionEvent<DialRotatePayload>),
    DialDown(ActionEvent<DialPayload>),
    DialUp(ActionEvent<DialPayload>),
    TouchTap(ActionEvent<TouchTapPayload>),
    DeviceDidConnect(DeviceEvent),
    DeviceDidDisconnect(DeviceEvent),
    SystemDidWakeUp,
    #[serde(other)]
    Unknown,
}

/// Parse one JSON message from the app.
pub fn parse_inbound(text: &str) -> Result<Inbound, serde_json::Error> {
    serde_json::from_str(text)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn will_appear_encoder() {
        let e = parse_inbound(
            r#"{"action":"com.x.dial","context":"ctx1","device":"dev1","event":"willAppear",
                "payload":{"controller":"Encoder","coordinates":{"column":2,"row":0},"isInMultiAction":false,"settings":{}}}"#,
        )
        .unwrap();
        let Inbound::WillAppear(ev) = e else { panic!("wrong event: {e:?}") };
        assert_eq!(ev.context, "ctx1");
        assert_eq!(ev.payload.controller, Some(ControllerKind::Encoder));
        assert_eq!(ev.payload.coordinates, Some(Coordinates { column: 2, row: 0 }));
    }

    #[test]
    fn dial_rotate() {
        let e = parse_inbound(
            r#"{"action":"a","context":"c","device":"d","event":"dialRotate",
                "payload":{"coordinates":{"column":0,"row":0},"pressed":true,"settings":{},"ticks":-3}}"#,
        )
        .unwrap();
        let Inbound::DialRotate(ev) = e else { panic!() };
        assert_eq!(ev.payload.ticks, -3);
        assert!(ev.payload.pressed);
    }

    #[test]
    fn dial_down_up_and_touch() {
        let down = parse_inbound(
            r#"{"action":"a","context":"c","device":"d","event":"dialDown","payload":{"controller":"Encoder","coordinates":{"column":1,"row":0},"settings":{}}}"#,
        )
        .unwrap();
        assert!(matches!(down, Inbound::DialDown(_)));
        let tap = parse_inbound(
            r#"{"action":"a","context":"c","device":"d","event":"touchTap","payload":{"coordinates":{"column":3,"row":0},"hold":true,"settings":{},"tapPos":[76,40]}}"#,
        )
        .unwrap();
        let Inbound::TouchTap(ev) = tap else { panic!() };
        assert!(ev.payload.hold);
        assert_eq!(ev.payload.tap_pos, Some([76, 40]));
    }

    #[test]
    fn key_down() {
        let e = parse_inbound(
            r#"{"action":"a","context":"c","device":"d","event":"keyDown","payload":{"coordinates":{"column":3,"row":1},"isInMultiAction":false,"settings":{},"state":0}}"#,
        )
        .unwrap();
        let Inbound::KeyDown(ev) = e else { panic!() };
        assert_eq!(ev.payload.coordinates, Some(Coordinates { column: 3, row: 1 }));
    }

    #[test]
    fn device_and_unknown_events() {
        let e = parse_inbound(
            r#"{"event":"deviceDidConnect","device":"dev","deviceInfo":{"name":"Stream Deck +","type":7,"size":{"columns":4,"rows":2}}}"#,
        )
        .unwrap();
        let Inbound::DeviceDidConnect(d) = e else { panic!() };
        assert_eq!(d.device_info["type"], 7);
        assert_eq!(parse_inbound(r#"{"event":"applicationDidLaunch","payload":{}}"#).unwrap(), Inbound::Unknown);
        assert_eq!(parse_inbound(r#"{"event":"systemDidWakeUp"}"#).unwrap(), Inbound::SystemDidWakeUp);
    }
}
