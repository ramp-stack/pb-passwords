use image::io::Reader as ImageReader;
use pelican_chk::{chk::{Context, Image}, ramp::maverick_os::Pixel};
use url::Url;

use std::{
    collections::HashMap,
    io::{Cursor, Read},
    sync::{Arc, Mutex, mpsc},
    time::Duration,
};

static MAX_ICON_BYTES: usize = 512 * 1024;

#[derive(Clone, Debug)]
pub struct SiteLogos {
    icons: Arc<Mutex<HashMap<String, Option<Image>>>>,
    requests: mpsc::SyncSender<String>,
}
impl Default for SiteLogos {
    fn default() -> Self {
        let icons = Arc::new(Mutex::new(HashMap::new()));
        let (requests, jobs) = mpsc::sync_channel::<String>(256);
        let jobs = Arc::new(Mutex::new(jobs));
        for _ in 0..4 {
            let (jobs, icons) = (jobs.clone(), icons.clone());
            std::thread::spawn(move || {
                while let Ok(domain) = {let jobs = jobs.lock().unwrap(); jobs.recv()} {
                    let icon = SiteLogos::fetch_icon(&domain);
                    icons.lock().unwrap().insert(domain, icon);
                }
            });
        }
        SiteLogos {icons, requests}
    }
}
impl SiteLogos {
    pub fn for_context(ctx: &Context) -> SiteLogos {
        if let Some(logos) = ctx.resource::<SiteLogos>() {return logos;}
        let logos = SiteLogos::default();
        ctx.set_resource(logos.clone());
        logos
    }

    // Only saved logins trigger lookups; incoming shares keep local artwork.
    pub fn get(&self, name: &str) -> Option<Image> {
        let domain = SiteLogos::domain_for(name)?;
        let mut icons = self.icons.lock().unwrap();
        if !icons.contains_key(&domain) && icons.len() < 256 {
            icons.insert(domain.clone(), None);
            self.requests.try_send(domain.clone()).unwrap();
        }
        icons.get(&domain).cloned().flatten()
    }
    fn domain_for(name: &str) -> Option<String> {
        let name = name.trim().to_lowercase();
        if name.contains('@') || name.starts_with('-') {return None;}
        if !name.chars().any(char::is_whitespace) && name.contains('.') {
            let address = if name.contains(':') {name} else {format!("https://{name}")};
            let url = Url::parse(&address).ok()?;
            if !matches!(url.scheme(), "https" | "http") {return None;}
            let domain = url.domain()?.trim_end_matches('.');
            return domain.contains('.').then(|| domain.to_owned());
        }
        // Match locally, including personalized names like “Ella’s Gmail”.
        let mut found = None;
        for word in name.split(|character: char| !character.is_alphanumeric()) {
            let domain = match word {
                "amazon" | "google" | "gmail" | "youtube" | "facebook" | "instagram" | "linkedin"
                | "github" | "gitlab" | "dropbox" | "figma" | "spotify" | "netflix" | "slack"
                | "discord" | "reddit" | "ebay" | "paypal" | "target" | "walmart" | "ikea"
                | "adobe" | "canva" | "openai" | "chatgpt" => format!("{word}.com"),
                "apple" | "icloud" => "apple.com".into(),
                "microsoft" | "office" | "onedrive" => "microsoft.com".into(),
                "outlook" | "hotmail" => "outlook.com".into(),
                "notion" => "notion.so".into(),
                "zoom" => "zoom.us".into(),
                _ => continue,
            };
            if found.as_ref().is_some_and(|previous| previous != &domain) {return None;}
            found = Some(domain);
        }
        found
    }
    fn fetch_icon(domain: &str) -> Option<Image> {
        let agent = ureq::AgentBuilder::new().timeout(Duration::from_secs(3)).redirects(2).build();
        let mut sources = vec![];
        if matches!(
            domain.trim_start_matches("www."), "gmail.com" | "mail.google.com" | "googlemail.com"
        ) {
            sources.push((
                "www.gstatic.com", "/images/branding/product/2x/gmail_2020q4_512dp.png",
            ));
        }
        sources.extend([
            "/apple-touch-icon.png", "/apple-touch-icon-precomposed.png",
            "/favicon.png", "/favicon.ico",
        ].map(|path| (domain, path)));
        let mut best = None;
        for (host, path) in sources {
            if let Some((size, icon)) = SiteLogos::fetch_image(&agent, host, path) {
                if size >= 128 {return Some(icon);}
                if best.as_ref().is_none_or(|(previous, _)| size > *previous) {
                    best = Some((size, icon));
                }
            }
        }
        best.map(|(_, icon)| icon)
    }
    fn fetch_image(agent: &ureq::Agent, domain: &str, path: &str) -> Option<(u32, Image)> {
        let response = agent.get(&format!("https://{domain}{path}")).call().ok()?;
        let mut bytes = Vec::new();
        response.into_reader().take(MAX_ICON_BYTES as u64 + 1).read_to_end(&mut bytes).ok()?;
        if bytes.len() > MAX_ICON_BYTES {return None;}
        let mut reader = ImageReader::new(Cursor::new(bytes)).with_guessed_format().ok()?;
        let mut limits = image::io::Limits::default();
        limits.max_image_width = Some(1024);
        limits.max_image_height = Some(1024);
        limits.max_alloc = Some(8 * 1024 * 1024);
        reader.limits(limits);
        let decoded = reader.decode().ok()?;
        let size = decoded.width().min(decoded.height());
        let content = if decoded.width() > 256 || decoded.height() > 256 {
            decoded.thumbnail(256, 256)
        } else {decoded}.into_rgba8();
        // Small icons keep their original size on a transparent canvas.
        let side = content.width().max(content.height()).max(128);
        let mut canvas = image::RgbaImage::new(side, side);
        image::imageops::overlay(
            &mut canvas, &content,
            i64::from((side - content.width()) / 2), i64::from((side - content.height()) / 2),
        );
        let pixels = canvas.pixels().map(|pixel| {
            let [red, green, blue, alpha] = pixel.0;
            Pixel {red, green, blue, alpha}
        }).collect();
        Some((size, Image::new((side, side), pixels)))
    }
}
