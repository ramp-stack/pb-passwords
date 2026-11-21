use chk::{AvatarContent, Context, Watcher, image::{self, io::Reader as ImageReader}};
use ramp::prism::hardware::{Image, Pixel};
use tokio::sync::watch;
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
    icons: Arc<Mutex<HashMap<String, Option<AvatarContent>>>>,
    requests: mpsc::SyncSender<String>,
    changes: watch::Receiver<()>,
}
impl Default for SiteLogos {
    fn default() -> Self {
        let icons = Arc::new(Mutex::new(HashMap::new()));
        let (requests, jobs) = mpsc::sync_channel::<String>(256);
        let jobs = Arc::new(Mutex::new(jobs));
        let (updates, changes) = watch::channel(());
        for _ in 0..4 {
            let (jobs, icons, updates) = (jobs.clone(), icons.clone(), updates.clone());
            std::thread::spawn(move || {
                loop {
                    let Ok(domain) = jobs.lock().unwrap().recv() else {break};
                    let icon = Self::fetch_icon(&domain).map(AvatarContent::image);
                    icons.lock().unwrap().insert(domain, icon);
                    updates.send_replace(());
                }
            });
        }
        Self {icons, requests, changes}
    }
}
impl Watcher for SiteLogos {
    type Output = ();
    async fn next(&mut self) -> Option<()> {self.changes.changed().await.ok()}
    fn get(&mut self, _: &mut Context) {self.changes.borrow_and_update();}
}
impl SiteLogos {
    pub fn web_url(value: &str) -> Result<Url, String> {
        let value = value.trim();
        if value.is_empty() {return Err("Add a website link first.".into());}
        if value.starts_with('-') {return Err("Enter a valid website link.".into());}
        let candidate =
            if value.contains(':') { value.to_owned() } else { format!("https://{value}") };
        let url = Url::parse(&candidate).map_err(|_| "Enter a valid website link.")?;
        if !matches!(url.scheme(), "https" | "http")
            || url.host_str().is_none()
            || !url.username().is_empty()
            || url.password().is_some()
        {
            return Err("Use an http or https website link without embedded credentials.".into());
        }
        Ok(url)
    }

    // Only saved logins trigger lookups; incoming shares keep local artwork.
    pub fn get(&self, name: &str, link: &str) -> Option<AvatarContent> {
        let domain = Self::domain_for(name, link)?;
        let mut icons = self.icons.lock().unwrap();
        if !icons.contains_key(&domain) && icons.len() < 256 {
            icons.insert(domain.clone(), None);
            self.requests.try_send(domain.clone()).unwrap();
        }
        icons.get(&domain).cloned().flatten()
    }
    #[cfg(target_os = "macos")]
    pub fn open_url(url: &Url) -> Result<(), String> {
        let status = std::process::Command::new("/usr/bin/open").arg(url.as_str()).status()
            .map_err(|_| "Could not open your browser.")?;
        if status.success() {Ok(())} else {Err("Could not open this website.".into())}
    }
    #[cfg(target_os = "ios")]
    pub fn open_url(url: &Url) -> Result<(), String> {
        use objc2::MainThreadMarker;
        use objc2_foundation::{NSDictionary, NSString, NSURL};
        use objc2_ui_kit::UIApplication;
        let main = MainThreadMarker::new().unwrap();
        let url = NSURL::URLWithString(&NSString::from_str(url.as_str())).unwrap();
        unsafe {
            UIApplication::sharedApplication(main)
                .openURL_options_completionHandler(&url, &NSDictionary::new(), None);
        }
        Ok(())
    }
    #[cfg(not(any(target_os = "macos", target_os = "ios")))]
    pub fn open_url(_: &Url) -> Result<(), String> {
        Err("Copy the link to open it in your browser.".into())
    }
    fn domain_for(name: &str, link: &str) -> Option<String> {
        if !link.trim().is_empty() {return Self::domain_from_url(link);}
        let name = name.trim().to_lowercase();
        if name.contains('@') {return None;}
        if !name.chars().any(char::is_whitespace) && name.contains('.') {
            return Self::domain_from_url(&name);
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
    fn domain_from_url(value: &str) -> Option<String> {
        let url = Self::web_url(value).ok()?;
        let domain = url.domain()?.trim_end_matches('.');
        domain.contains('.').then(|| domain.to_owned())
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
            if let Some((size, icon)) = Self::fetch_image(&agent, host, path) {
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
