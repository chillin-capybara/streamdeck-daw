//! Builders for messages sent to the Stream Deck app.

use base64::Engine;
use serde_json::{Value, json};

/// Registration message (first message after connecting).
pub fn register(register_event: &str, plugin_uuid: &str) -> Value {
    json!({ "event": register_event, "uuid": plugin_uuid })
}

/// Update touch-strip layout items. `payload` maps layout item keys to
/// values or property objects.
pub fn set_feedback(context: &str, payload: Value) -> Value {
    json!({ "event": "setFeedback", "context": context, "payload": payload })
}

/// Switch the touch-strip layout (built-in id like `$B1` or a JSON file path).
pub fn set_feedback_layout(context: &str, layout: &str) -> Value {
    json!({ "event": "setFeedbackLayout", "context": context, "payload": { "layout": layout } })
}

/// Set a key image from a data URI (see [`svg_data_uri`]).
pub fn set_image(context: &str, image: &str) -> Value {
    json!({ "event": "setImage", "context": context, "payload": { "image": image, "target": 0 } })
}

pub fn set_title(context: &str, title: &str) -> Value {
    json!({ "event": "setTitle", "context": context, "payload": { "title": title, "target": 0 } })
}

pub fn show_alert(context: &str) -> Value {
    json!({ "event": "showAlert", "context": context })
}

/// Write to the Stream Deck log (`~/Library/Logs/ElgatoStreamDeck`).
pub fn log_message(message: &str) -> Value {
    json!({ "event": "logMessage", "payload": { "message": message } })
}

/// Encode an SVG document as a base64 data URI.
pub fn svg_data_uri(svg: &str) -> String {
    format!("data:image/svg+xml;base64,{}", base64::engine::general_purpose::STANDARD.encode(svg))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn message_shapes() {
        assert_eq!(register("registerPlugin", "U"), json!({"event":"registerPlugin","uuid":"U"}));
        assert_eq!(
            set_feedback("c", json!({"title":"Vox"})),
            json!({"event":"setFeedback","context":"c","payload":{"title":"Vox"}})
        );
        assert_eq!(set_image("c", "data:x")["payload"]["image"], "data:x");
        assert_eq!(set_feedback_layout("c", "layouts/dial.json")["payload"]["layout"], "layouts/dial.json");
        assert_eq!(log_message("hi")["payload"]["message"], "hi");
    }

    #[test]
    fn svg_uri() {
        assert_eq!(svg_data_uri("<svg/>"), "data:image/svg+xml;base64,PHN2Zy8+");
    }
}
