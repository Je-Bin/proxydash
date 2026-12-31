//! Client de l'API Proxmox VE.
//!
//! Deux modes d'authentification sont geres :
//!   - le jeton d'API (PVEAPIToken), le plus simple a configurer ;
//!   - le ticket de session, obtenu avec un identifiant et un mot de passe.
//!
//! Le mode ticket est utile quand l'utilisateur ne peut pas creer de jeton
//! sur le noeud, et il permet aussi de tester une connexion depuis
//! l'interface avant d'enregistrer la configuration.

use std::time::Duration;

use reqwest::header::{HeaderValue, AUTHORIZATION, COOKIE};
use reqwest::{Method, StatusCode};
use serde::de::DeserializeOwned;

use crate::config::ProxmoxConfig;
use crate::error::AppError;

/// Identifiants de connexion a un cluster Proxmox.
#[derive(Clone, Debug, Default)]
pub struct ProxmoxCredentials {
    pub endpoint: String,
    pub token_id: String,
    pub secret: String,
    pub username: String,
    pub password: String,
    pub verify_tls: bool,
}

impl ProxmoxCredentials {
    /// Vrai quand les identifiants suffisent a interroger le cluster.
    pub fn is_complete(&self) -> bool {
        if self.endpoint.trim().is_empty() {
            return false;
        }
        (!self.token_id.trim().is_empty() && !self.secret.trim().is_empty())
            || (!self.username.trim().is_empty() && !self.password.is_empty())
    }

    /// Vrai quand le mode ticket est utilise.
    pub fn uses_ticket(&self) -> bool {
        self.token_id.trim().is_empty() && !self.username.trim().is_empty()
    }

    /// Description courte, sans aucun secret.
    pub fn describe(&self) -> String {
        if self.endpoint.trim().is_empty() {
            return "aucun cluster".to_string();
        }
        if !self.token_id.trim().is_empty() {
            format!("{} (jeton {})", self.endpoint, self.token_id)
        } else if !self.username.trim().is_empty() {
            format!("{} (ticket {})", self.endpoint, self.username)
        } else {
            self.endpoint.clone()
        }
    }
}

impl From<&ProxmoxConfig> for ProxmoxCredentials {
    fn from(cfg: &ProxmoxConfig) -> Self {
        Self {
            endpoint: cfg.endpoint.clone(),
            token_id: cfg.token_id.clone(),
            secret: cfg.secret.clone(),
            username: cfg.username.clone(),
            password: cfg.password.clone(),
            verify_tls: cfg.verify_tls,
        }
    }
}

/// Duree de vie d'un ticket de session mis en cache.
///
/// Proxmox garde un ticket deux heures ; il est renouvele bien avant.
const TICKET_TTL: Duration = Duration::from_secs(3600);

#[derive(Clone)]
pub struct ProxmoxClient {
    http: reqwest::Client,
    base: String,
    auth: String,
    credentials: ProxmoxCredentials,
    /// Ticket de session en cours, avec son jeton CSRF et son instant
    /// d'obtention. Sans ce cache, chaque appel de l'API renvoyait le mot
    /// de passe du compte au cluster.
    ticket: std::sync::Arc<tokio::sync::Mutex<Option<(String, String, std::time::Instant)>>>,
}

impl ProxmoxClient {
    /// Construit un client a partir des identifiants de la configuration.
    pub fn new(cfg: &ProxmoxConfig) -> Result<Self, AppError> {
        Self::with_credentials(&ProxmoxCredentials::from(cfg))
    }

    /// Construit un client a partir d'identifiants libres.
    pub fn with_credentials(credentials: &ProxmoxCredentials) -> Result<Self, AppError> {
        if credentials.endpoint.trim().is_empty() {
            return Err(AppError::Config("proxmox.endpoint is required".to_string()));
        }

        let http = reqwest::Client::builder()
            .user_agent(concat!("proxydash/", env!("CARGO_PKG_VERSION")))
            .danger_accept_invalid_certs(!credentials.verify_tls)
            .timeout(Duration::from_secs(25))
            .build()
            .map_err(|e| AppError::Config(format!("cannot build http client: {e}")))?;

        let auth =
            if !credentials.token_id.trim().is_empty() && !credentials.secret.trim().is_empty() {
                format!(
                    "PVEAPIToken={}={}",
                    credentials.token_id, credentials.secret
                )
            } else {
                String::new()
            };

        Ok(Self {
            http,
            base: credentials.endpoint.trim_end_matches('/').to_string(),
            auth,
            credentials: credentials.clone(),
            ticket: std::sync::Arc::new(tokio::sync::Mutex::new(None)),
        })
    }

    /// Identifiants utilises par ce client.
    pub fn credentials(&self) -> &ProxmoxCredentials {
        &self.credentials
    }

    fn auth_value(&self) -> Result<HeaderValue, AppError> {
        HeaderValue::from_str(&self.auth)
            .map_err(|e| AppError::Config(format!("invalid api token header: {e}")))
    }

    /// Demande un ticket de session a Proxmox et le renvoie avec le jeton
    /// de protection contre les requetes forgees.
    pub async fn login(&self) -> Result<(String, String), AppError> {
        if self.credentials.username.trim().is_empty() {
            return Err(AppError::Config(
                "proxmox.username is required for the ticket mode".to_string(),
            ));
        }

        let url = format!("{}/api2/json/access/ticket", self.base);
        let response = self
            .http
            .post(&url)
            .form(&[
                ("username", self.credentials.username.as_str()),
                ("password", self.credentials.password.as_str()),
            ])
            .send()
            .await
            .map_err(|e| AppError::Proxmox(format!("login: {e}")))?;

        let status = response.status();
        let payload: serde_json::Value = response
            .json()
            .await
            .map_err(|e| AppError::Proxmox(format!("login: invalid json: {e}")))?;

        if !status.is_success() {
            let message = payload
                .get("message")
                .and_then(|value| value.as_str())
                .unwrap_or("authentication refused")
                .to_string();
            return Err(AppError::Proxmox(format!("login refused: {message}")));
        }

        let data = payload
            .get("data")
            .ok_or_else(|| AppError::Proxmox("login: missing data field".to_string()))?;
        let ticket = data
            .get("ticket")
            .and_then(|value| value.as_str())
            .ok_or_else(|| AppError::Proxmox("login: missing ticket".to_string()))?
            .to_string();
        let csrf = data
            .get("CSRFPreventionToken")
            .and_then(|value| value.as_str())
            .unwrap_or("")
            .to_string();

        Ok((ticket, csrf))
    }

    /// Ticket de session, reutilise tant qu'il est valide.
    async fn session_ticket(&self) -> Result<(String, String), AppError> {
        {
            let guard = self.ticket.lock().await;
            if let Some((ticket, csrf, obtained_at)) = guard.as_ref() {
                if obtained_at.elapsed() < TICKET_TTL {
                    return Ok((ticket.clone(), csrf.clone()));
                }
            }
        }
        let (ticket, csrf) = self.login().await?;
        let mut guard = self.ticket.lock().await;
        *guard = Some((ticket.clone(), csrf.clone(), std::time::Instant::now()));
        Ok((ticket, csrf))
    }

    /// Oublie le ticket en cache.
    async fn forget_ticket(&self) {
        let mut guard = self.ticket.lock().await;
        *guard = None;
    }

    /// Envoie une requete a l'API, en renouvelant une seule fois le ticket
    /// de session quand le cluster le refuse.
    ///
    /// Un ticket expire ou revoque (changement de mot de passe, session
    /// fermee) repond 401 : sans ce renouvellement, le cache gardait un
    /// ticket mort jusqu'a son expiration et tout le tableau de bord
    /// affichait une erreur d'authentification.
    async fn send(&self, method: Method, path: &str) -> Result<reqwest::Response, AppError> {
        let url = format!("{}/api2/json{}", self.base, path);
        let mode_ticket = self.auth.is_empty();
        let mut nouvelle_authentification = false;

        loop {
            let mut request = self.http.request(method.clone(), &url);
            if mode_ticket {
                let (ticket, csrf) = self.session_ticket().await?;
                request = request.header(COOKIE, format!("PVEAuthCookie={ticket}"));
                if method == Method::POST {
                    request = request.header("CSRFPreventionToken", csrf);
                }
            } else {
                request = request.header(AUTHORIZATION, self.auth_value()?);
            }

            let response = request
                .send()
                .await
                .map_err(|e| AppError::Proxmox(format!("{path}: {e}")))?;

            let refusee = matches!(
                response.status(),
                StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN
            );
            if mode_ticket && refusee && !nouvelle_authentification {
                nouvelle_authentification = true;
                self.forget_ticket().await;
                continue;
            }
            return Ok(response);
        }
    }

    /// Interroge une route de l'API et renvoie le champ data.
    pub async fn get_data<T: DeserializeOwned>(&self, path: &str) -> Result<T, AppError> {
        let response = self.send(Method::GET, path).await?;

        let status = response.status();
        if !status.is_success() {
            let body = response.text().await.unwrap_or_default();
            let body: String = body.chars().take(300).collect();
            return Err(AppError::Proxmox(format!(
                "{path} returned {status}: {body}"
            )));
        }

        let payload: serde_json::Value = response
            .json()
            .await
            .map_err(|e| AppError::Proxmox(format!("{path}: invalid json: {e}")))?;

        let data = payload
            .get("data")
            .cloned()
            .ok_or_else(|| AppError::Proxmox(format!("{path}: missing data field")))?;

        serde_json::from_value(data).map_err(|e| AppError::Proxmox(format!("{path}: {e}")))
    }

    /// Envoie une commande a une route de l'API.
    pub async fn post(&self, path: &str) -> Result<(), AppError> {
        let response = self.send(Method::POST, path).await?;

        let status = response.status();
        if !status.is_success() {
            let body = response.text().await.unwrap_or_default();
            let body: String = body.chars().take(300).collect();
            return Err(AppError::Proxmox(format!(
                "{path} returned {status}: {body}"
            )));
        }
        Ok(())
    }

    /// Verifie que les identifiants permettent de joindre le cluster.
    pub async fn verify(&self) -> Result<serde_json::Value, AppError> {
        self.get_data::<serde_json::Value>("/cluster/status").await
    }
}
