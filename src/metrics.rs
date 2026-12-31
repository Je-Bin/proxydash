//! Mesure de la memoire utilisee par le processus.
//!
//! Sur Linux, la valeur exacte est lue dans /proc/self/status. Sur les
//! autres systemes, la consommation maximale est lue avec getrusage, ce qui
//! donne un ordre de grandeur fiable.

use std::sync::Mutex;
use std::time::{Duration, Instant};

/// Memoire resident du processus, en octets.
pub fn rss_bytes() -> Option<u64> {
    if let Some(value) = linux_rss() {
        return Some(value);
    }
    fallback_rss()
}

/// Memoire resident lue dans /proc/self/status.
fn linux_rss() -> Option<u64> {
    let status = std::fs::read_to_string("/proc/self/status").ok()?;
    for line in status.lines() {
        if let Some(rest) = line.strip_prefix("VmRSS:") {
            let kilobytes: u64 = rest.split_whitespace().next()?.parse().ok()?;
            return Some(kilobytes * 1024);
        }
    }
    None
}

/// Memoire maximale du processus, lue avec getrusage.
fn fallback_rss() -> Option<u64> {
    unsafe {
        let mut usage: libc::rusage = std::mem::zeroed();
        if libc::getrusage(libc::RUSAGE_SELF, &mut usage) != 0 {
            return None;
        }
        #[cfg(target_os = "macos")]
        {
            // Sur macOS, ru_maxrss est exprime en octets.
            Some(usage.ru_maxrss as u64)
        }
        #[cfg(not(target_os = "macos"))]
        {
            // Sur Linux, ru_maxrss est exprime en kilo-octets.
            Some(usage.ru_maxrss as u64 * 1024)
        }
    }
}

/// Valeur mise en cache, avec le moment de la mesure.
type CachedValue = std::sync::Arc<Mutex<Option<(Instant, Option<u64>)>>>;

/// Cache court de la mesure, pour ne pas lire /proc a chaque requete.
#[derive(Clone)]
pub struct RssCache {
    value: CachedValue,
    ttl: Duration,
}

impl Default for RssCache {
    fn default() -> Self {
        Self::new(Duration::from_secs(5))
    }
}

impl RssCache {
    pub fn new(ttl: Duration) -> Self {
        Self {
            value: std::sync::Arc::new(Mutex::new(None)),
            ttl,
        }
    }

    /// Memoire du processus, mise en cache quelques secondes.
    pub fn get(&self) -> Option<u64> {
        if let Ok(guard) = self.value.lock() {
            if let Some((stamp, value)) = *guard {
                if stamp.elapsed() < self.ttl {
                    return value;
                }
            }
        }
        let value = rss_bytes();
        if let Ok(mut guard) = self.value.lock() {
            *guard = Some((Instant::now(), value));
        }
        value
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rss_is_reported() {
        let value = rss_bytes().expect("la memoire doit etre lisible");
        assert!(value > 0);
    }
}
