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
        let from = match parse_boundary(from) {
            Some(boundary) => boundary,
            None => return false,
        };
        let to = match parse_boundary(to) {
            Some(boundary) => boundary,
            None => return false,
        };
        in_quiet_window(from, to, chrono::Local::now().time())
    }
}

/// A boundary of the quiet window.
#[derive(Clone, Debug)]
struct Boundary {
    time: chrono::NaiveTime,
    /// The boundary is 24:00 : it closes the day.
    end_of_day: bool,
}

/// Read a "HH:MM" boundary.
fn parse_boundary(text: &str) -> Option<Boundary> {
    let mut pieces = text.trim().split(':');
    let hour: u32 = pieces.next()?.parse().ok()?;
    let minute: u32 = pieces.next().unwrap_or("0").parse().ok()?;
    if hour > 24 || minute > 59 {
        return None;
    }
    Some(Boundary {
        time: chrono::NaiveTime::from_hms_opt(hour % 24, minute, 0)?,
        end_of_day: hour == 24,
    })
}

/// Tell if an hour falls inside a quiet window.
///
/// A window that crosses midnight, like "22:00-07:00", stays active
/// after midnight. A window closing at 24:00 covers the whole day.
fn in_quiet_window(from: Boundary, to: Boundary, now: chrono::NaiveTime) -> bool {
    if to.end_of_day {
        return now >= from.time;
    }
    if from.time <= to.time {
        now >= from.time && now < to.time
    } else {
        now >= from.time || now < to.time
    }
}

#[derive(Serialize)]
#[serde(untagged)]
enum Body {
    Ntfy {
        /// The topic is omitted when it is not set: ntfy rejects a null
        /// value.
        #[serde(skip_serializing_if = "Option::is_none")]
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

/// Maximum length of a message, Discord refuses anything longer.
const MAX_MESSAGE_CHARS: usize = 2000;

/// Window in which the state changes of a service are counted.
pub const FLAP_WINDOW_SECONDS: i64 = 15 * 60;

/// Count the state changes of a service in the window.
///
/// The moments are kept in the list, the old ones are dropped. The count
/// tells whether the service oscillates.
pub fn count_transitions(moments: &mut Vec<i64>, now: i64) -> (usize, bool) {
    moments.push(now);
    let limite = now - FLAP_WINDOW_SECONDS;
    moments.retain(|moment| *moment > limite);
    let count = moments.len();
    (count, count >= FLAP_COUNT)
}

/// Number of changes in the window that make a service unstable.
///
/// Three changes in a quarter of an hour mean a service that oscillates:
/// one alert is sent, not one per change.
pub const FLAP_COUNT: usize = 3;

fn build(config: &NotifyConfig, service: &str, status: &str, title: &str, message: &str) -> Body {
    // Une alerte d'oscillation est plus importante qu'un retour en ligne,
    // moins qu'une panne.
    let priority = match status {
        "down" => 5,
        "flap" => 4,
        _ => 3,
    };
    let tags = if status == "down" {
        vec!["rotating_light".to_string()]
    } else {
        vec!["white_check_mark".to_string()]
    };
    // La troncature vaut pour tous les gabarits : le resume quotidien peut
    // depasser la limite acceptee par un serveur de notification.
    let limiter = |texte: &str| -> String { texte.chars().take(MAX_MESSAGE_CHARS).collect() };
    let summary = limiter(&format!("{} : {}", title, message));

    match config.template.to_lowercase().as_str() {
        "ntfy" => Body::Ntfy {
            topic: config.topic.clone(),
            title: title.to_string(),
            message: limiter(message),
            priority,
            tags,
        },
        "slack" => Body::Text { text: summary },
        "discord" => Body::Content { content: summary },
        "gotify" => Body::Gotify {
            title: title.to_string(),
            message: limiter(message),
            priority,
        },
        _ => Body::Generic {
            title: title.to_string(),
            message: limiter(message),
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

    let url = webhook_url(config);
    let mut request = client
        .post(&url)
        .json(&build(config, service, status, title, message));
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
        Err(e) => tracing::warn!(
            "notification impossible: {}",
            crate::services::sanitize_error(&e.to_string())
        ),
    }
}

/// Build the URL of the webhook.
///
/// The ntfy topic is appended when the URL has no path of its own: a
/// bare server address would otherwise receive the message.
fn webhook_url(config: &NotifyConfig) -> String {
    let mut url = config.url.trim().to_string();
    if config.template.eq_ignore_ascii_case("ntfy") {
        if let Some(topic) = &config.topic {
            if !topic.is_empty() && !has_path(&url) {
                url = format!("{}/{}", url.trim_end_matches('/'), topic);
            }
        }
    }
    url
}

/// Tell if an URL already contains a path.
fn has_path(url: &str) -> bool {
    let rest = match url.find("://") {
        Some(index) => &url[index + 3..],
        None => url,
    };
    match rest.find('/') {
        Some(slash) => !rest[slash + 1..].trim_matches('/').is_empty(),
        None => false,
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn trois_bascules_en_quinze_minutes_font_un_service_instable() {
        let mut moments: Vec<i64> = Vec::new();
        let debut = 1_700_000_000;
        assert_eq!(count_transitions(&mut moments, debut).0, 1);
        assert_eq!(count_transitions(&mut moments, debut + 60).0, 2);
        let (compte, instable) = count_transitions(&mut moments, debut + 120);
        assert_eq!(compte, 3);
        assert!(instable);
        // Hors de la fenetre, le compteur repart de zero.
        let (compte, instable) = count_transitions(&mut moments, debut + 20 * 60);
        assert_eq!(compte, 1);
        assert!(!instable);
    }

    use super::*;

    fn time(hour: u32, minute: u32) -> chrono::NaiveTime {
        chrono::NaiveTime::from_hms_opt(hour, minute, 0).unwrap()
    }

    #[test]
    fn quiet_window_over_midnight() {
        let from = parse_boundary("22:00").unwrap();
        let to = parse_boundary("07:00").unwrap();
        assert!(in_quiet_window(from.clone(), to.clone(), time(23, 0)));
        assert!(in_quiet_window(from.clone(), to.clone(), time(3, 0)));
        assert!(!in_quiet_window(from, to, time(12, 0)));
    }

    #[test]
    fn quiet_window_inside_the_day() {
        let from = parse_boundary("09:00").unwrap();
        let to = parse_boundary("18:00").unwrap();
        assert!(in_quiet_window(from.clone(), to.clone(), time(12, 0)));
        assert!(!in_quiet_window(from.clone(), to.clone(), time(20, 0)));
    }

    #[test]
    fn quiet_window_ending_at_midnight() {
        let from = parse_boundary("00:00").unwrap();
        let to = parse_boundary("24:00").unwrap();
        assert!(in_quiet_window(from.clone(), to.clone(), time(12, 0)));
        assert!(in_quiet_window(from, to, time(0, 0)));
    }

    #[test]
    fn invalid_boundaries_disable_the_quiet_period() {
        assert!(parse_boundary("abc").is_none());
        assert!(parse_boundary("25:00").is_none());
        assert!(parse_boundary("10:70").is_none());
    }

    #[test]
    fn ntfy_topic_is_added_to_a_bare_host() {
        let config = NotifyConfig {
            enabled: true,
            url: "http://ntfy.lan".to_string(),
            template: "ntfy".to_string(),
            topic: Some("proxydash".to_string()),
            ..NotifyConfig::default()
        };
        assert_eq!(webhook_url(&config), "http://ntfy.lan/proxydash");
    }

    #[test]
    fn ntfy_topic_is_not_added_twice() {
        let config = NotifyConfig {
            enabled: true,
            url: "http://ntfy.lan/proxydash".to_string(),
            template: "ntfy".to_string(),
            topic: Some("autre".to_string()),
            ..NotifyConfig::default()
        };
        assert_eq!(webhook_url(&config), "http://ntfy.lan/proxydash");
    }

    #[test]
    fn ntfy_body_without_topic() {
        let config = NotifyConfig {
            template: "ntfy".to_string(),
            ..NotifyConfig::default()
        };
        let body =
            serde_json::to_value(build(&config, "Sonarr", "down", "titre", "message")).unwrap();
        assert!(body.get("topic").is_none());
        assert_eq!(body["priority"], 5);
        assert_eq!(body["title"], "titre");
    }

    #[test]
    fn body_follows_the_template() {
        let slack = NotifyConfig {
            template: "slack".to_string(),
            ..NotifyConfig::default()
        };
        let body =
            serde_json::to_value(build(&slack, "Sonarr", "down", "titre", "message")).unwrap();
        assert!(body["text"].as_str().unwrap().contains("titre"));

        let discord = NotifyConfig {
            template: "discord".to_string(),
            ..NotifyConfig::default()
        };
        let body =
            serde_json::to_value(build(&discord, "Sonarr", "up", "titre", "message")).unwrap();
        assert!(body["content"].as_str().unwrap().contains("titre"));

        let gotify = NotifyConfig {
            template: "gotify".to_string(),
            ..NotifyConfig::default()
        };
        let body =
            serde_json::to_value(build(&gotify, "Sonarr", "up", "titre", "message")).unwrap();
        assert_eq!(body["priority"], 3);
        assert_eq!(body["message"], "message");
    }

    #[test]
    fn long_messages_are_truncated() {
        let config = NotifyConfig {
            template: "discord".to_string(),
            ..NotifyConfig::default()
        };
        let message = "x".repeat(5000);
        let body =
            serde_json::to_value(build(&config, "Sonarr", "down", "titre", &message)).unwrap();
        assert_eq!(
            body["content"].as_str().unwrap().chars().count(),
            MAX_MESSAGE_CHARS
        );
    }
}
