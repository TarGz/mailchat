// Notifications to the iPhone app through Apple (APNs), signed with the team's APNs key.
//
// Settings, from the environment (all three, or no notifications):
//   APNS_KEY_PATH   the AuthKey_XXXX.p8 file
//   APNS_KEY_ID     its Key ID
//   APNS_TEAM_ID    the Apple Developer team
//   APNS_TOPIC      the app's bundle ID (default org.terraz.mailchat.ios)
use std::sync::Mutex;

pub struct Apns {
    key: jsonwebtoken::EncodingKey,
    key_id: String,
    team: String,
    topic: String,
    http: reqwest::blocking::Client,
    /// Apple wants the same token for up to an hour: (token, made at).
    jwt: Mutex<Option<(String, i64)>>,
}

/// One notification: who wrote, about what.
pub struct Alert {
    pub title: String,
    pub body: String,
    pub thread: String,
    pub message_id: i64,
}

pub enum Sent {
    Ok,
    /// The iPhone no longer takes notifications for this app: forget its token.
    Gone,
    Failed(String),
}

impl Apns {
    pub fn from_env() -> Option<Apns> {
        let path = std::env::var("APNS_KEY_PATH").ok()?;
        let key_id = std::env::var("APNS_KEY_ID").ok()?;
        let team = std::env::var("APNS_TEAM_ID").ok()?;
        let topic = std::env::var("APNS_TOPIC").unwrap_or_else(|_| "org.terraz.mailchat.ios".into());
        let pem = std::fs::read(&path).map_err(|e| println!("APNs key {path}: {e}")).ok()?;
        let key = jsonwebtoken::EncodingKey::from_ec_pem(&pem).map_err(|e| println!("APNs key {path}: {e}")).ok()?;
        let http = reqwest::blocking::Client::builder()
            .timeout(std::time::Duration::from_secs(15))
            .build()
            .map_err(|e| println!("APNs client: {e}"))
            .ok()?;
        Some(Apns { key, key_id, team, topic, http, jwt: Mutex::new(None) })
    }

    fn jwt(&self) -> Result<String, String> {
        let now = crate::db::now();
        let mut cached = self.jwt.lock().unwrap();
        if let Some((t, at)) = cached.as_ref() {
            if now - at < 40 * 60 {
                return Ok(t.clone());
            }
        }
        let mut header = jsonwebtoken::Header::new(jsonwebtoken::Algorithm::ES256);
        header.kid = Some(self.key_id.clone());
        let claims = serde_json::json!({ "iss": self.team, "iat": now });
        let t = jsonwebtoken::encode(&header, &claims, &self.key).map_err(|e| e.to_string())?;
        *cached = Some((t.clone(), now));
        Ok(t)
    }

    /// env is "production" (TestFlight, App Store) or "sandbox" (built in Xcode).
    pub fn send(&self, device: &str, env: &str, a: &Alert) -> Sent {
        let host = if env == "sandbox" { "api.sandbox.push.apple.com" } else { "api.push.apple.com" };
        let jwt = match self.jwt() {
            Ok(t) => t,
            Err(e) => return Sent::Failed(e),
        };
        let payload = serde_json::json!({
            "aps": {
                "alert": { "title": a.title, "body": a.body },
                "sound": "default",
                "thread-id": a.thread,
            },
            "message": a.message_id,
        });
        let r = self
            .http
            .post(format!("https://{host}/3/device/{device}"))
            .header("authorization", format!("bearer {jwt}"))
            .header("apns-topic", &self.topic)
            .header("apns-push-type", "alert")
            .header("apns-priority", "10")
            .json(&payload)
            .send();
        match r {
            Ok(r) if r.status().is_success() => Sent::Ok,
            Ok(r) => {
                let status = r.status().as_u16();
                let why = r.text().unwrap_or_default();
                if status == 410 || why.contains("BadDeviceToken") || why.contains("Unregistered") {
                    Sent::Gone
                } else {
                    Sent::Failed(format!("{status} {why}"))
                }
            }
            Err(e) => Sent::Failed(e.to_string()),
        }
    }
}

/// The one sorting rule, for every app: the category the account chose for this sender (Move
/// to…), then order words, then bulk mail (an unsubscribe link, a no-reply address), else a
/// person. "people", "orders" or "others".
pub fn category(learned: Option<&str>, from_addr: &str, subject: &str, bulk: bool) -> &'static str {
    match learned {
        Some("people") => return "people",
        Some("orders") => return "orders",
        Some("others") => return "others",
        _ => {}
    }
    const ORDER: [&str; 16] = [
        "order", "receipt", "invoice", "shipped", "delivery", "payment", "pickup", "booking", "renewal", "refund", "commande", "facture",
        "livraison", "colis", "billet", "reçu",
    ];
    const BULK: [&str; 9] = ["noreply", "no-reply", "news", "newsletter", "notification", "info@", "marketing", "hello@", "contact@"];
    let text = format!("{subject} {from_addr}").to_lowercase();
    let addr = from_addr.to_lowercase();
    if ORDER.iter().any(|w| text.contains(w)) {
        "orders"
    } else if bulk || BULK.iter().any(|b| addr.starts_with(b)) || addr.contains("noreply") {
        "others"
    } else {
        "people"
    }
}
