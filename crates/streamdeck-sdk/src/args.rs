use std::fmt;

/// Launch arguments passed by the Stream Deck app.
#[derive(Debug, Clone, PartialEq)]
pub struct RegistrationArgs {
    pub port: u16,
    pub plugin_uuid: String,
    pub register_event: String,
    /// Application / device information (JSON).
    pub info: serde_json::Value,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ArgsError {
    Missing(&'static str),
    Invalid(&'static str, String),
}

impl fmt::Display for ArgsError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ArgsError::Missing(k) => write!(f, "missing launch argument {k}"),
            ArgsError::Invalid(k, v) => write!(f, "invalid launch argument {k}: {v}"),
        }
    }
}

impl std::error::Error for ArgsError {}

impl RegistrationArgs {
    /// Parse from the process arguments.
    pub fn from_env() -> Result<Self, ArgsError> {
        Self::parse(std::env::args().skip(1))
    }

    /// Parse `-key value` pairs (program name excluded).
    pub fn parse<I, S>(args: I) -> Result<Self, ArgsError>
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        let (mut port, mut uuid, mut event, mut info) = (None, None, None, None);
        let mut it = args.into_iter().map(Into::into);
        while let Some(key) = it.next() {
            let value = it.next();
            match key.as_str() {
                "-port" => port = value,
                "-pluginUUID" => uuid = value,
                "-registerEvent" => event = value,
                "-info" => info = value,
                _ => {}
            }
        }
        let port_str = port.ok_or(ArgsError::Missing("-port"))?;
        let port = port_str.parse().map_err(|_| ArgsError::Invalid("-port", port_str))?;
        let info = match info {
            Some(s) => serde_json::from_str(&s).map_err(|e| ArgsError::Invalid("-info", e.to_string()))?,
            None => serde_json::Value::Null,
        };
        Ok(Self {
            port,
            plugin_uuid: uuid.ok_or(ArgsError::Missing("-pluginUUID"))?,
            register_event: event.ok_or(ArgsError::Missing("-registerEvent"))?,
            info,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_stream_deck_arguments() {
        let a = RegistrationArgs::parse([
            "-port",
            "28196",
            "-pluginUUID",
            "ABC123",
            "-registerEvent",
            "registerPlugin",
            "-info",
            r#"{"application":{"version":"8.0.0"}}"#,
        ])
        .unwrap();
        assert_eq!(a.port, 28196);
        assert_eq!(a.plugin_uuid, "ABC123");
        assert_eq!(a.register_event, "registerPlugin");
        assert_eq!(a.info["application"]["version"], "8.0.0");
    }

    #[test]
    fn missing_and_invalid_arguments() {
        assert_eq!(RegistrationArgs::parse(["-pluginUUID", "x"]), Err(ArgsError::Missing("-port")));
        assert!(matches!(
            RegistrationArgs::parse(["-port", "abc", "-pluginUUID", "x", "-registerEvent", "r"]),
            Err(ArgsError::Invalid("-port", _))
        ));
    }
}
