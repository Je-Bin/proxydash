//! Generic webhook notifications.
//!
//! One URL is enough to reach ntfy, Slack, Discord, Gotify or any custom
//! receiver: the body is built from the selected template.

use serde::Serialize;

#[derive(Debug, Clone, Default, serde::Deserialize, serde::Serialize)]
pub struct NotifyConfig {
    /// Enable the notifications.
    #[serde(default)]
    pub enabled: bool,
    /// Target URL: http://ntfy.lan/topic, a Slack or Discord webhook, ...
    #[serde(default)]
    pub url: String,
    /// ntfy, slack, discord, gotify or default.
    #[serde(default)]
    pub template: String,
    /// Extra HTTP header, for example "Authorization: Bearer xxx".
    #[serde(default)]
    pub header: Option<String>,
    /// Topic used by the ntfy template when the URL has no path.
    #[serde(default)]
    pub topic: Option<String>,
    /// Quiet period, for example "22:00-07:00". Down events are still sent.
    #[serde(default)]
    pub quiet_hours: Option<String>,
    /// Hour of the daily summary, 8 by default.
    #[serde(default = "default_summary_hour")]
    pub summary_hour: u32,
}

fn default_summary_hour() -> u32 {
    8
}

impl NotifyConfig {
    /// True when the current time falls inside the quiet period.
    pub fn is_quiet(&self) -> bool {
        let window = match &self.quiet_hours {
            Some(window) => window,
            None => return false,
        };
        let (from, to) = match window.split_once('-') {
            Some(parts) => parts,
            None => return false,
        };
        let now = chrono::Local::now().time();
        let parse = |text: &str| -> Option<chrono::NaiveTime> {
            let mut pieces = text.trim().split(':');
            let hour: u32 = pieces.next()?.parse().ok()?;
            let minute: u32 = pieces.next().unwrap_or("0").parse().ok()?;
            chrono::NaiveTime::from_hms_opt(hour % 24, minute % 60, 0)
        };
        let (from, to) = match (parse(from), parse(to)) {
            (Some(from), Some(to)) => (from, to),
            _ => return false,
        };
        let time = now;
        if from <= to {
            time >= from && time < to
        } else {
            time >= from || time < to
        }
    }
}

#[derive(Serialize)]
#[serde(untagged)]
enum Body {
    Ntfy {
        topic: Option<String>,
        title: String,
        message: String,
        priority: u8,
        tags: Vec<String>,
    },
    Text {
        text: String,
    },
    Content {
        content: String,
    },
    Gotify {
        title: String,
        message: String,
        priority: u8,
    },
    Generic {
        title: String,
        message: String,
        service: String,
        status: String,
        timestamp: i64,
    },
}

fn build(config: &NotifyConfig, service: &str, status: &str, title: &str, message: &str) -> Body {
    let priority = if status == "down" { 5 } else { 3 };
    let tags = if status == "down" {
        vec!["rotating_light".to_string()]
    } else {
        vec!["white_check_mark".to_string()]
    };
    let summary = format!("{} : {}", title, message);

    match config.template.to_lowercase().as_str() {
        "ntfy" => Body::Ntfy {
            topic: config.topic.clone(),
            title: title.to_string(),
            message: message.to_string(),
            priority,
            tags,
        },
        "slack" => Body::Text { text: summary },
        "discord" => Body::Content { content: summary },
        "gotify" => Body::Gotify {
            title: title.to_string(),
            message: message.to_string(),
            priority,
        },
        _ => Body::Generic {
            title: title.to_string(),
            message: message.to_string(),
            service: service.to_string(),
            status: status.to_string(),
            timestamp: crate::state::now_ts(),
        },
    }
}

/// Send a notification, ignoring any delivery error.
pub async fn send(
    client: &reqwest::Client,
    config: &NotifyConfig,
    service: &str,
    status: &str,
    title: &str,
    message: &str,
) {
    if !config.enabled || config.url.trim().is_empty() {
        return;
    }

    let mut url = config.url.trim().to_string();
    if config.template.eq_ignore_ascii_case("ntfy") {
        if let Some(topic) = &config.topic {
            if !topic.is_empty() && url.ends_with('/') {
                url = format!("{}{}", url, topic);
            }
        }
    }

    let mut request = client.post(&url).json(&build(config, service, status, title, message));
    if let Some(header) = &config.header {
        if let Some((name, value)) = header.split_once(':') {
            request = request.header(name.trim(), value.trim());
        }
    }

    match request.send().await {
        Ok(response) => {
            if !response.status().is_success() {
                tracing::warn!("notification refusee: HTTP {}", response.status());
            }
        }
        Err(e) => tracing::warn!("notification impossible: {e}"),
    }
}
