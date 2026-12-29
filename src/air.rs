pub mod storage {
    use pelican_chk::chk::{
        Action, Activity, Air, Context, Contract, Display, Id, Image, Instance, ListItem, Name,
        Outcome, Visual,
    };
    use pelican_chk::ramp::prism::air::{Metadata, Update};
    use rand::{rngs::OsRng, seq::SliceRandom};
    use serde::{Deserialize, Serialize};
    use zeroize::{Zeroize, ZeroizeOnDrop};

    use std::{
        collections::{BTreeMap, BTreeSet},
        fmt,
    };

    use crate::logo::SiteLogos;

    #[derive(Clone, Default, Serialize, Deserialize, Hash, PartialEq, Eq, Zeroize, ZeroizeOnDrop)]
    pub struct Entry {
        pub id: String,
        pub title: String,
        pub username: String,
        pub password: String,
        // AIR encodes fields by position. Keep this slot empty so Notes stays in place.
        #[serde(rename = "url")]
        reserved: String,
        pub notes: String,
    }
    impl Entry {
        pub fn generate_password() -> String {
            let words: Vec<_> = include_str!("../resources/wordlists/words.txt")
                .split_ascii_whitespace().collect();
            (0..6).map(|_| *words.choose(&mut OsRng).unwrap()).collect::<Vec<_>>().join(" ")
        }

        pub fn label(&self) -> &str {
            if !self.title.trim().is_empty() {return &self.title;}
            if !self.username.trim().is_empty() {return &self.username;}
            "Generated Password"
        }
        pub fn prepare_share(&mut self) {
            self.id.clear();
            self.reserved.zeroize();
        }
        pub fn size(&self) -> usize {
            self.title.len() + self.username.len() + self.password.len()
                + self.reserved.len() + self.notes.len()
        }
        pub fn validate(&self) -> Result<(), String> {
            if self.password.is_empty() {
                Err("Enter a password.".into())
            } else if self.size() > 32 * 1024 || self.title.len() > 256 {
                Err("This entry is too long. Shorten the app name or notes.".into())
            } else {
                Ok(())
            }
        }

        pub fn peanut() -> Image {
            Image::read(include_bytes!("../resources/login-icons/peanut.png").as_slice()).unwrap()
        }
        pub fn row(&self, avatar: Image, action: Option<Action>) -> ListItem {
            let subtitle = match (self.title.trim().is_empty(), self.username.trim().is_empty()) {
                (true, true) => Some(self.password.clone()),
                (false, false) => Some(self.username.clone()),
                _ => None,
            };
            ListItem {
                id: Id::hash(&self.id), title: self.label().into(), subtitle,
                secondary: None, visual: Some(Visual::Image(avatar)), badge: false, flair: None, action,
            }
        }

        pub fn fields(&self) -> [(&str, &str, usize); 4] {
            [
                ("Username", &self.username, 4096), ("Password", &self.password, 4096),
                ("App/Website", &self.title, 256), ("Notes", &self.notes, 16384),
            ]
        }

        pub fn items(&self) -> Vec<Display> {
            self.fields().into_iter().filter(|(_, text, _)| !text.is_empty())
                .map(|(label, text, _)| Display::data(label, text, vec![])).collect()
        }
    }
    impl fmt::Debug for Entry {
        fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
            f.write_str("Entry([REDACTED])")
        }
    }

    #[derive(Clone, Debug, Serialize, Deserialize, Hash)]
    pub enum PasswordAction {
        Put(Entry),
        Delete(String),
    }
    #[derive(Clone, Debug, Serialize, Deserialize, Hash)]
    pub struct PasswordContract {
        owner: Name,
        records: BTreeMap<String, Entry>,
        deleted: BTreeSet<String>,
    }
    impl Contract for PasswordContract {
        type Message = PasswordAction;
        type Init = ();
        type Result = Result<(), String>;
        fn id() -> Id { Id::hash("org.ramp.pb-passwords.passwords.v1") }
        fn init(_: (), metadata: Metadata) -> Self {
            PasswordContract {
                owner: metadata.signer, records: BTreeMap::new(), deleted: BTreeSet::new(),
            }
        }
        fn apply(&mut self, message: PasswordAction, metadata: Metadata) -> Self::Result {
            if metadata.signer != self.owner {
                return Err("Only the owner can change saved logins.".into());
            }
            match message {
                PasswordAction::Put(entry) => {
                    entry.validate()?;
                    if entry.id.is_empty() || self.deleted.contains(&entry.id) {
                        return Err("This login no longer exists.".into());
                    }
                    self.records.insert(entry.id.clone(), entry);
                }
                PasswordAction::Delete(id) => {
                    self.records.remove(&id).ok_or("This login no longer exists.")?;
                    self.deleted.insert(id);
                }
            }
            Ok(())
        }
    }
    impl PasswordContract {
        pub fn rows(ctx: &Context, logos: &SiteLogos, open: Option<fn(&Context, String) -> Activity>) -> Vec<ListItem> {
            let store = PasswordStore::new(&ctx.air());
            let passwords = store.0.pending();
            let mut entries: Vec<_> = passwords.records.values().collect();
            entries.sort_by_cached_key(|entry| entry.label().to_lowercase());
            let fallback = Entry::peanut();
            entries.into_iter().map(|entry| {
                let icon = logos.get(&entry.title).unwrap_or_else(|| fallback.clone());
                entry.row(icon, open.map(|open| {
                    let id = entry.id.clone();
                    Action::run("Open", move |ctx| Ok(Outcome::Open(open(ctx, id.clone()))))
                }))
            }).collect()
        }
    }

    #[derive(Clone)]
    pub struct PasswordStore(Instance<PasswordContract>);
    impl PasswordStore {
        pub fn new(air: &Air) -> Self {
            let passwords = air.instances::<PasswordContract>();
            PasswordStore(passwords.list().into_values()
                .find(|instance| instance.pending().owner == air.me())
                .unwrap_or_else(|| passwords.create(())))
        }
        pub fn entry(&self, id: &str) -> Result<Entry, String> {
            self.0.pending().records.get(id).cloned()
                .ok_or_else(|| "This login no longer exists.".into())
        }
        pub fn selected(&self, ids: &[Id]) -> Result<Vec<Entry>, String> {
            let passwords = self.0.pending();
            ids.iter().map(|id| {
                passwords.records.values().find(|entry| Id::hash(&entry.id) == *id).cloned()
                    .ok_or_else(|| "This login no longer exists.".into())
            }).collect()
        }
        pub fn create(&mut self) -> Result<String, String> {
            let id = uuid::Uuid::new_v4().simple().to_string();
            self.save(Entry {
                id: id.clone(), title: String::new(), username: String::new(),
                password: Entry::generate_password(), reserved: String::new(), notes: String::new(),
            })?;
            Ok(id)
        }
        pub fn save(&mut self, mut entry: Entry) -> Result<(), String> {
            entry.reserved.zeroize();
            entry.validate()?;
            self.0.send(PasswordAction::Put(entry)).pending().clone()
        }
        pub async fn delete(&mut self, id: &str) -> Result<(), String> {
            let receipt = self.0.send(PasswordAction::Delete(id.into()));
            receipt.confirmed().await
        }
        // Stable IDs preserve edited or deleted imports when a save is repeated.
        pub async fn import_shared(&mut self, transfer: Id, mut entry: Entry) -> Result<(), String> {
            entry.reserved.zeroize();
            let id = PasswordStore::shared_entry_id(transfer);
            let mut updates = self.0.clone();
            while self.0.confirmed().is_none_or(|snapshot| {
                !snapshot.records.contains_key(&id) && !snapshot.deleted.contains(&id)
            }) {
                let pending = {
                    let snapshot = self.0.pending();
                    snapshot.records.contains_key(&id) || snapshot.deleted.contains(&id)
                };
                if pending {
                    if let Update::Confirmed(Err(error)) = updates.next().await {
                        let snapshot = self.0.pending();
                        if !snapshot.records.contains_key(&id) && !snapshot.deleted.contains(&id) {
                            return Err(error);
                        }
                    }
                } else {
                    entry.id = id;
                    return self.0.send(PasswordAction::Put(entry)).confirmed().await;
                }
            }
            Ok(())
        }
        fn shared_entry_id(transfer: Id) -> String {
            Id::hash(&("peanut-butter-passwords.received-login.v1", transfer)).to_string()[..32]
                .to_owned()
        }
    }
}

pub mod sharing {
    use pelican_chk::chk::{
        Action, Activity, Air, Context, Contract, Get, Id, Instance, ListItem, Name, Outcome,
        profile::Profile,
    };
    use pelican_chk::ramp::prism::air::Metadata;
    use serde::{Deserialize, Serialize};

    use std::fmt;

    use crate::air::storage::{Entry, PasswordStore};

    #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
    pub enum TransferStatus { Pending, Accepted, Declined }

    #[derive(Clone, Copy, Debug, Hash, Serialize, Deserialize)]
    pub enum TransferAction { Accept, Decline, Share(Name) }

    #[derive(Clone, Debug, Hash, Serialize, Deserialize)]
    pub struct LoginTransferInit {
        pub recipient: Name,
        pub nonce: Id,
        pub entry: Entry,
    }

    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub enum TransferError { Unauthorized, Invalid, Closed }
    impl fmt::Display for TransferError {
        fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
            f.write_str(match self {
                TransferError::Unauthorized => "Only the intended recipient can save or decline this login.",
                TransferError::Invalid => "This shared login is invalid.",
                TransferError::Closed => "This shared login has already been handled.",
            })
        }
    }

    #[derive(Clone, Debug, Hash, Serialize, Deserialize)]
    pub struct LoginTransfer {
        pub sender: Name,
        pub recipient: Name,
        pub entry: Entry,
        pub status: TransferStatus,
    }
    impl Contract for LoginTransfer {
        type Message = TransferAction;
        type Init = LoginTransferInit;
        type Result = Result<(), TransferError>;
        fn id() -> Id { Id::hash("org.ramp.peanut-butter-passwords.LoginTransfer.v2") }
        fn init(init: Self::Init, metadata: Metadata) -> Self {
            LoginTransfer {
                sender: metadata.signer,
                recipient: init.recipient,
                entry: init.entry,
                status: TransferStatus::Pending,
            }
        }
        fn apply(&mut self, action: Self::Message, metadata: Metadata) -> Self::Result {
            self.validate()?;
            if metadata.signer != self.recipient { return Err(TransferError::Unauthorized); }
            let status = match action {
                TransferAction::Accept => TransferStatus::Accepted,
                TransferAction::Decline => TransferStatus::Declined,
                TransferAction::Share(_) => return Err(TransferError::Unauthorized),
            };
            if self.status == status { return Ok(()); }
            if self.status != TransferStatus::Pending { return Err(TransferError::Closed); }
            self.status = status;
            Ok(())
        }
    }
    impl LoginTransfer {
        pub fn contact_selector(ctx: &Context, add: Activity, link: Option<Activity>) -> Get {
            let mut actions = vec![Action::open("New contact", "add_user", add)];
            if let Some(link) = link {actions.push(Action::open("Share link", "link", link));}
            Get::select("Contacts", Profile::selectable_contacts(ctx, &[]), 1.., actions)
        }

        pub fn rows(ctx: &Context, open: fn(&Context, Instance<LoginTransfer>) -> Activity) -> Vec<ListItem> {
            let air = ctx.air();
            let image = Entry::peanut();
            air.instances::<LoginTransfer>().list().into_values().filter_map(|instance| {
                let transfer = instance.confirmed()?;
                if !transfer.needs_attention(air.me()) {return None;}
                let opened = instance.clone();
                let mut row = transfer.entry.row(image.clone(), Some(Action::run("Open", move |ctx| {
                    Ok(Outcome::Open(open(ctx, opened.clone())))
                })));
                row.id = instance.id();
                Some(row)
            }).collect()
        }

        pub fn needs_attention(&self, me: Name) -> bool {
            self.recipient == me && self.status == TransferStatus::Pending
                && self.validate().is_ok()
        }

        pub fn validate(&self) -> Result<(), TransferError> {
            if self.sender == self.recipient || self.entry.validate().is_err() {
                return Err(TransferError::Invalid);
            }
            Ok(())
        }
        pub async fn send(air: &Air, entry: Entry, recipient: Name) -> Result<Instance<LoginTransfer>, String> {
            LoginTransfer::send_with_nonce(air, entry, recipient, Id::random()).await
        }
        pub async fn send_with_nonce(air: &Air, mut entry: Entry, recipient: Name, nonce: Id) -> Result<Instance<LoginTransfer>, String> {
            if recipient == air.me() {
                return Err("Choose another person’s AirName.".into());
            }
            entry.prepare_share();
            entry.validate()?;
            let mut transfer = air.instances::<LoginTransfer>().create(LoginTransferInit {
                recipient, nonce, entry,
            });
            transfer.share(recipient);
            while transfer.confirmed().is_none() { transfer.next().await; }
            Ok(transfer)
        }
        pub async fn receive(air: &Air, store: &mut PasswordStore, transfer: &mut Instance<LoginTransfer>) -> Result<(), String> {
            let entry = {
                let snapshot = transfer.pending();
                snapshot.validate().map_err(|e| e.to_string())?;
                if snapshot.recipient != air.me() {
                    return Err(TransferError::Unauthorized.to_string());
                }
                if snapshot.status == TransferStatus::Declined {
                    return Err(TransferError::Closed.to_string());
                }
                snapshot.entry.clone()
            };
            // Acknowledge only after the private copy is confirmed.
            store.import_shared(transfer.id(), entry).await?;
            transfer.send(TransferAction::Accept).confirmed().await.map_err(|e| e.to_string())
        }
        pub async fn decline(air: &Air, transfer: &mut Instance<LoginTransfer>) -> Result<(), String> {
            if transfer.pending().recipient != air.me() {
                return Err(TransferError::Unauthorized.to_string());
            }
            transfer.send(TransferAction::Decline).confirmed().await.map_err(|e| e.to_string())
        }
    }
}

pub mod requests {
    use pelican_chk::chk::{
        Action, Activity, Air, Context, Contract, Get, Id, Image, Instance, ListItem, Name, Outcome,
        Visual, profile::Profile,
    };
    use pelican_chk::ramp::prism::air::Metadata;
    use serde::{Deserialize, Serialize};

    use std::{collections::BTreeSet, fmt};

    use crate::air::storage::{Entry, PasswordContract, PasswordStore};
    use crate::logo::SiteLogos;

    pub static REQUEST_IMAGE: &[u8] = include_bytes!("../resources/illustrations/password-request.png");
    static MAX_RESPONSES: usize = 32;
    static MAX_RESPONSE_BYTES: usize = 512 * 1024;

    #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
    pub enum RequestStatus { Pending, Accepted, Denied, Responded }

    #[derive(Clone, Debug, Hash, Serialize, Deserialize)]
    pub enum RequestAction {
        Accept,
        Deny,
        Respond(Vec<Entry>),
        MarkReceived,
    }

    #[derive(Clone, Hash, Serialize, Deserialize)]
    pub struct LoginRequestInit {
        pub recipient: Name,
        pub subject: String,
        pub nonce: Id,
    }
    impl fmt::Debug for LoginRequestInit {
        fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
            f.write_str("LoginRequestInit([REDACTED])")
        }
    }

    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub enum RequestError {
        Unauthorized,
        Invalid,
        Closed,
        NotAccepted,
        EmptyResponse,
        TooManyResponses,
        ResponseTooLarge,
        Unavailable,
    }
    impl fmt::Display for RequestError {
        fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
            f.write_str(match self {
                RequestError::Unauthorized => "Only the intended person can handle this request.",
                RequestError::Invalid => "This password request is invalid.",
                RequestError::Closed => "This request has already been handled.",
                RequestError::NotAccepted => "Accept this request before choosing passwords.",
                RequestError::EmptyResponse => "Choose at least one login to share.",
                RequestError::TooManyResponses => "Choose up to 32 logins at a time.",
                RequestError::ResponseTooLarge => "These logins are too large to send together. Choose fewer.",
                RequestError::Unavailable => "This password request is not available yet.",
            })
        }
    }

    #[derive(Clone, Hash, PartialEq, Eq, Serialize, Deserialize)]
    pub struct LoginRequest {
        pub requester: Name,
        pub recipient: Name,
        pub subject: String,
        pub status: RequestStatus,
        pub created_at: u64,
        pub responses: Vec<Entry>,
        pub response_saved: bool,
    }
    impl fmt::Debug for LoginRequest {
        fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
            f.write_str("LoginRequest([REDACTED])")
        }
    }
    impl Contract for LoginRequest {
        type Message = RequestAction;
        type Init = LoginRequestInit;
        type Result = Result<(), RequestError>;
        fn id() -> Id { Id::hash("org.ramp.peanut-butter-passwords.LoginRequest.v2") }
        fn init(init: Self::Init, metadata: Metadata) -> Self {
            LoginRequest {
                requester: metadata.signer,
                recipient: init.recipient,
                subject: init.subject,
                status: RequestStatus::Pending,
                created_at: metadata.timestamp / 1_000_000_000,
                responses: vec![],
                response_saved: false,
            }
        }
        fn apply(&mut self, action: Self::Message, metadata: Metadata) -> Self::Result {
            self.validate()?;
            let actor = if matches!(action, RequestAction::MarkReceived) {
                self.requester
            } else {
                self.recipient
            };
            if metadata.signer != actor { return Err(RequestError::Unauthorized); }
            match action {
                RequestAction::MarkReceived if self.status == RequestStatus::Responded => {
                    self.response_saved = true
                }
                RequestAction::Accept
                    if matches!(self.status, RequestStatus::Pending | RequestStatus::Accepted) =>
                {
                    self.status = RequestStatus::Accepted
                }
                RequestAction::Deny if self.status != RequestStatus::Responded => {
                    self.status = RequestStatus::Denied
                }
                RequestAction::Respond(entries) => {
                    LoginRequest::validate_response(&entries)?;
                    match self.status {
                        RequestStatus::Accepted => {
                            self.responses = entries;
                            self.status = RequestStatus::Responded;
                        }
                        RequestStatus::Responded if self.responses == entries => {}
                        RequestStatus::Pending => return Err(RequestError::NotAccepted),
                        _ => return Err(RequestError::Closed),
                    }
                }
                _ => return Err(RequestError::Closed),
            }
            Ok(())
        }
    }
    impl LoginRequest {
        pub fn selector(ctx: &Context, logos: &SiteLogos) -> Get {
            Get::select("Passwords", PasswordContract::rows(ctx, logos, None), 1..=MAX_RESPONSES, vec![])
        }

        pub fn rows(ctx: &Context, open: impl Fn(&Context, Instance<LoginRequest>) -> Activity + Clone + 'static) -> (Vec<ListItem>, Vec<ListItem>) {
            let air = ctx.air();
            let me = air.me();
            let mut requests: Vec<_> = air.instances::<LoginRequest>().list().into_values()
                .filter(|instance| instance.confirmed().is_some_and(|request| {
                    request.validate().is_ok() && !request.response_saved
                        && (request.requester == me || request.recipient == me)
                        && !(request.recipient == me && request.status == RequestStatus::Responded)
                })).collect();
            requests.sort_by(|a, b| {
                b.confirmed().unwrap().created_at.cmp(&a.confirmed().unwrap().created_at)
                    .then_with(|| a.id().cmp(&b.id()))
            });
            let image = Image::read(REQUEST_IMAGE).unwrap();
            let (mut incoming, mut sent) = (Vec::new(), Vec::new());
            for instance in requests {
                let request = instance.confirmed().unwrap();
                let (peer, rows) = if request.recipient == me {
                    (request.requester, &mut incoming)
                } else {(request.recipient, &mut sent)};
                let (opened, open) = (instance.clone(), open.clone());
                let name = Profile::username(&air, peer);
                rows.push(ListItem {
                    id: instance.id(), title: request.title(),
                    subtitle: Some(format!("{name} · {}", request.status(me))),
                    secondary: None, visual: Some(Visual::Image(image.clone())),
                    badge: request.needs_attention(me), flair: None,
                    action: Some(Action::run("Open", move |ctx| {
                        Ok(Outcome::Open(open(ctx, opened.clone())))
                    })),
                });
            }
            (incoming, sent)
        }

        pub fn needs_attention(&self, me: Name) -> bool {
            self.validate().is_ok() && !self.response_saved
                && ((self.recipient == me
                    && matches!(self.status, RequestStatus::Pending | RequestStatus::Accepted))
                    || (self.requester == me && self.status == RequestStatus::Responded))
        }

        pub fn validate(&self) -> Result<(), RequestError> {
            if self.requester == self.recipient
                || LoginRequest::validate_subject(&self.subject).as_deref() != Ok(self.subject.as_str())
            {
                return Err(RequestError::Invalid);
            }
            if self.status == RequestStatus::Responded {
                LoginRequest::validate_response(&self.responses)?;
            } else if !self.responses.is_empty() || self.response_saved {
                return Err(RequestError::Invalid);
            }
            Ok(())
        }
        pub fn validate_subject(subject: &str) -> Result<String, String> {
            let subject = subject.trim();
            if subject.is_empty() {
                Err("Enter the app or website you’re asking for.".into())
            } else if subject.len() > 256 {
                Err("This request is too long. Use a shorter app or website name.".into())
            } else {
                Ok(subject.to_owned())
            }
        }
        pub async fn send_request(air: &Air, recipient: Name, subject: String) -> Result<Instance<LoginRequest>, String> {
            let subject = LoginRequest::validate_subject(&subject)?;
            if recipient == air.me() {
                return Err("Choose another person’s AirName.".into());
            }
            let mut request = air.instances::<LoginRequest>().create(LoginRequestInit {
                recipient, subject, nonce: Id::random(),
            });
            request.notify(true);
            request.share(recipient);
            while request.confirmed().is_none() { request.next().await; }
            Ok(request)
        }
        pub async fn accept(air: &Air, request: &mut Instance<LoginRequest>) -> Result<(), String> {
            LoginRequest::act(air, request, RequestAction::Accept).await
        }
        pub async fn deny(air: &Air, request: &mut Instance<LoginRequest>) -> Result<(), String> {
            LoginRequest::act(air, request, RequestAction::Deny).await
        }
        pub async fn respond(air: &Air, request: &mut Instance<LoginRequest>, mut entries: Vec<Entry>) -> Result<(), String> {
            for entry in &mut entries {entry.prepare_share();}
            LoginRequest::validate_response(&entries).map_err(|e| e.to_string())?;
            LoginRequest::act(air, request, RequestAction::Respond(entries)).await
        }
        pub async fn receive_response(air: &Air, store: &mut PasswordStore, request: &mut Instance<LoginRequest>) -> Result<(), String> {
            let entries = {
                let snapshot = request.confirmed()
                    .ok_or_else(|| RequestError::Unavailable.to_string())?;
                snapshot.validate().map_err(|e| e.to_string())?;
                if snapshot.requester != air.me() {
                    return Err(RequestError::Unauthorized.to_string());
                }
                if snapshot.status != RequestStatus::Responded {
                    return Err(RequestError::Closed.to_string());
                }
                snapshot.responses.clone()
            };
            for (index, entry) in entries.into_iter().enumerate() {
                store.import_shared(LoginRequest::response_id(request.id(), index), entry).await?;
            }
            LoginRequest::act(air, request, RequestAction::MarkReceived).await
        }
        pub fn validate_response(entries: &[Entry]) -> Result<(), RequestError> {
            if entries.is_empty() { return Err(RequestError::EmptyResponse); }
            if entries.len() > MAX_RESPONSES { return Err(RequestError::TooManyResponses); }
            let mut total = 0;
            for entry in entries {
                if entry.validate().is_err() || !entry.id.is_empty() {
                    return Err(RequestError::Invalid);
                }
                total += entry.size();
            }
            if total > MAX_RESPONSE_BYTES { Err(RequestError::ResponseTooLarge) } else { Ok(()) }
        }
        fn title(&self) -> String {
            if self.status != RequestStatus::Responded {return self.subject.clone();}
            let mut seen = BTreeSet::new();
            let names = self.responses.iter().map(Entry::label)
                .filter(|name| seen.insert(*name)).collect::<Vec<_>>();
            let mut title = names.iter().take(2).copied().collect::<Vec<_>>().join(", ");
            if names.len() > 2 {title.push_str(&format!(" + {} more", names.len() - 2));}
            title
        }

        fn status(&self, me: Name) -> &'static str {
            match self.status {
                RequestStatus::Pending if self.recipient == me => "Waiting for you",
                RequestStatus::Pending => "Request sent",
                RequestStatus::Accepted if self.recipient == me => "Choose passwords",
                RequestStatus::Accepted => "Accepted",
                RequestStatus::Denied => "Request denied",
                RequestStatus::Responded if self.response_saved => "Logins saved",
                RequestStatus::Responded if self.requester == me => "Logins ready to save",
                RequestStatus::Responded => "Logins sent",
            }
        }

        async fn act(air: &Air, request: &mut Instance<LoginRequest>, action: RequestAction) -> Result<(), String> {
            {
                let snapshot = request.confirmed()
                    .ok_or_else(|| RequestError::Unavailable.to_string())?;
                snapshot.validate().map_err(|e| e.to_string())?;
                let actor = if matches!(action, RequestAction::MarkReceived) {
                    snapshot.requester
                } else {
                    snapshot.recipient
                };
                if air.me() != actor { return Err(RequestError::Unauthorized.to_string()); }
            }
            request.send(action).confirmed().await.map_err(|e| e.to_string())
        }
        fn response_id(request: Id, index: usize) -> Id {
            Id::hash(&("peanut-butter-passwords.request-response.v1", request, index as u64))
        }
    }
}

pub mod invitations {
    use pelican_chk::chk::{
        Action, Activity, Air, Context, Contract, Id, Image, Instance, ListItem, Name, Outcome,
        Visual, profile::Profile,
    };
    use pelican_chk::ramp::maverick_os::shared::{Key, Services};
    use pelican_chk::ramp::prism::air::{ContractDelivery, Metadata};
    use serde::{Deserialize, Serialize};
    use tokio::sync::oneshot;

    use std::{collections::BTreeMap, fmt, future::Future};

    use crate::air::{
        requests::{LoginRequest, REQUEST_IMAGE},
        sharing::{LoginTransfer, TransferAction, TransferStatus},
        storage::{Entry, PasswordStore},
    };

    static LINK_PREFIX: &str = "https://therampstack.com/pb-passwords/invite.html#invite=";

    pub type InvitationLink = (Name, Id, Id);

    #[derive(Clone, Hash, Serialize, Deserialize)]
    pub enum PasswordInvitation {
        Login { sender: Name, token: Id, entry: Entry, handled: BTreeMap<Name, TransferStatus> },
        Request { sender: Name, token: Id, subject: String, handled: BTreeMap<Name, TransferStatus> },
    }
    impl fmt::Debug for PasswordInvitation {
        fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
            f.write_str("PasswordInvitation([REDACTED])")
        }
    }
    impl Contract for PasswordInvitation {
        type Message = TransferAction;
        type Init = PasswordInvitation;
        type Result = Result<(), String>;
        fn id() -> Id {Id::hash("org.ramp.pb-passwords.invitation.v1")}
        fn init(mut invitation: Self::Init, metadata: Metadata) -> Self {
            match &mut invitation {
                PasswordInvitation::Login {sender, handled, ..}
                | PasswordInvitation::Request {sender, handled, ..} => {
                    *sender = metadata.signer;
                    handled.clear();
                }
            }
            invitation
        }
        fn apply(&mut self, action: TransferAction, metadata: Metadata) -> Self::Result {
            if let TransferAction::Share(recipient) = action {
                self.validate()?;
                if metadata.signer != self.sender() {
                    return Err("Only the creator can share this invite.".into());
                }
                match self {
                    PasswordInvitation::Login {handled, ..}
                    | PasswordInvitation::Request {handled, ..} => {
                        handled.entry(recipient).or_insert(TransferStatus::Pending);
                    }
                }
                return Ok(());
            }
            if metadata.signer == self.sender() && matches!(action, TransferAction::Accept) {
                return Err("You cannot handle your own invitation.".into());
            }
            let status = match action {
                TransferAction::Accept => TransferStatus::Accepted,
                TransferAction::Decline => TransferStatus::Declined,
                TransferAction::Share(_) => unreachable!(),
            };
            if self.status(metadata.signer) == status {return Ok(());}
            self.validate()?;
            if self.status(metadata.signer) != TransferStatus::Pending {
                return Err("This invitation has already been handled.".into());
            }
            match self {
                PasswordInvitation::Login {handled, ..}
                | PasswordInvitation::Request {handled, ..} => {handled.insert(metadata.signer, status);}
            }
            Ok(())
        }
    }
    impl PasswordInvitation {
        pub fn url(&self, id: Id) -> String {
            let (sender, id, token) = self.link(id);
            format!("{LINK_PREFIX}{sender}.{id}.{token}")
        }

        pub fn parse(value: &str) -> Option<InvitationLink> {
            let value = value.trim();
            let (payload, separator) = if let Some(payload) = value.strip_prefix(LINK_PREFIX) {
                (payload, '.')
            } else {(value.strip_prefix("pb-passwords://invite/")?, '/')};
            let mut parts = payload.split(separator);
            let (sender, id, token) = (parts.next()?, parts.next()?, parts.next()?);
            let link: InvitationLink = (sender.parse().ok()?, id.parse().ok()?, token.parse().ok()?);
            (parts.next().is_none() && link.0.to_string() == sender
                && link.1.to_string() == id && link.2.to_string() == token).then_some(link)
        }

        pub fn rows(ctx: &Context, open: impl Fn(&Context, Instance<PasswordInvitation>) -> Activity + Clone + 'static) -> Vec<ListItem> {
            let air = ctx.air();
            let me = air.me();
            let image = Image::read(REQUEST_IMAGE).unwrap();
            air.instances::<PasswordInvitation>().list().into_values().filter_map(|instance| {
                let invitation = instance.confirmed()?;
                if invitation.validate().is_err() {return None;}
                let sender = invitation.sender();
                if sender == me {
                    if matches!(&*invitation, PasswordInvitation::Request {..})
                        && invitation.answered() {return None;}
                } else if invitation.status(me) != TransferStatus::Pending {return None;}
                let (opened, open) = (instance.clone(), open.clone());
                Some(ListItem {
                    id: instance.id(), title: invitation.title().into(),
                    subtitle: Some(if sender == me {"Anyone with the link".into()} else {
                        Profile::username(&air, sender)
                    }),
                    secondary: None, visual: Some(Visual::Image(image.clone())),
                    badge: invitation.needs_attention(me), flair: None,
                    action: Some(Action::run("Open", move |ctx| {
                        Ok(Outcome::Open(open(ctx, opened.clone())))
                    })),
                })
            }).collect()
        }

        pub fn needs_attention(&self, me: Name) -> bool {
            self.sender() != me && self.status(me) == TransferStatus::Pending
                && self.validate().is_ok()
        }

        pub fn sender(&self) -> Name {
            match self {
                PasswordInvitation::Login {sender, ..}
                | PasswordInvitation::Request {sender, ..} => *sender,
            }
        }
        pub fn title(&self) -> &str {
            match self {
                PasswordInvitation::Login {entry, ..} => entry.label(),
                PasswordInvitation::Request {subject, ..} => subject,
            }
        }
        pub fn status(&self, name: Name) -> TransferStatus {
            match self {
                PasswordInvitation::Login {handled, ..}
                | PasswordInvitation::Request {handled, ..} => {
                    handled.get(&name).copied().unwrap_or(TransferStatus::Pending)
                }
            }
        }
        pub fn answered(&self) -> bool {
            match self {
                PasswordInvitation::Login {handled, ..}
                | PasswordInvitation::Request {handled, ..} => {
                    handled.values().any(|status| *status == TransferStatus::Accepted)
                }
            }
        }
        pub fn deleted(&self) -> bool {self.status(self.sender()) == TransferStatus::Declined}
        pub fn recipients(&self) -> Vec<Name> {
            match self {
                PasswordInvitation::Login {handled, ..} | PasswordInvitation::Request {handled, ..} => {
                    handled.keys().copied().filter(|name| *name != self.sender()).collect()
                }
            }
        }
        pub async fn share_with(air: &Air, invitation: &mut Instance<PasswordInvitation>, recipients: &[Name]) -> Result<(), String> {
            {
                let snapshot = invitation.confirmed().ok_or("This invitation is still loading.")?;
                snapshot.validate()?;
                if snapshot.sender() != air.me() {return Err("Only the creator can share this invite.".into());}
            }
            for recipient in recipients {
                invitation.share(*recipient);
                invitation.send(TransferAction::Share(*recipient)).confirmed().await?;
            }
            Ok(())
        }
        pub async fn delete(air: &Air, invitation: &mut Instance<PasswordInvitation>) -> Result<(), String> {
            if invitation.pending().sender() != air.me() {
                return Err("Only the creator can delete this invite.".into());
            }
            invitation.send(TransferAction::Decline).confirmed().await
        }
        pub async fn share(air: &Air, mut entry: Entry) -> Result<Instance<PasswordInvitation>, String> {
            entry.prepare_share();
            PasswordInvitation::publish(air, PasswordInvitation::Login {
                sender: air.me(), token: Id::random(), entry, handled: BTreeMap::new(),
            }).await
        }
        pub async fn request(air: &Air, subject: String) -> Result<Instance<PasswordInvitation>, String> {
            let subject = LoginRequest::validate_subject(&subject)?;
            PasswordInvitation::publish(air, PasswordInvitation::Request {
                sender: air.me(), token: Id::random(), subject, handled: BTreeMap::new(),
            }).await
        }
        pub async fn receive(air: Air, (sender, id, token): InvitationLink) -> Result<Instance<PasswordInvitation>, String> {
            let mut invitation = PasswordInvitation::transport(
                ContractDelivery::receive_contract::<PasswordInvitation>(
                    air, sender, token, id,
                ),
            ).await;
            while invitation.confirmed().is_none() {invitation.next().await;}
            {
                let snapshot = invitation.confirmed().unwrap();
                if snapshot.link(id) != (sender, id, token) {
                    return Err("This invitation link does not match the shared invitation.".into());
                }
                snapshot.validate()?;
            }
            Ok(invitation)
        }
        pub async fn save(air: &Air, store: &mut PasswordStore, invitation: &mut Instance<PasswordInvitation>) -> Result<(), String> {
            let entry = {
                let snapshot = invitation.confirmed().ok_or("This invitation is still loading.")?;
                snapshot.check(air.me())?;
                let PasswordInvitation::Login {entry, ..} = &*snapshot else {
                    return Err("This invitation requests a password.".into());
                };
                if snapshot.status(air.me()) == TransferStatus::Accepted {return Ok(());}
                entry.clone()
            };
            store.import_shared(invitation.id(), entry).await?;
            invitation.send(TransferAction::Accept).confirmed().await
        }
        pub async fn reply(air: &Air, invitation: &mut Instance<PasswordInvitation>, mut entries: Vec<Entry>) -> Result<(), String> {
            let recipient = {
                let snapshot = invitation.confirmed().ok_or("This invitation is still loading.")?;
                snapshot.check(air.me())?;
                if !matches!(&*snapshot, PasswordInvitation::Request {..}) {
                    return Err("This invitation contains a shared password.".into());
                }
                if snapshot.status(air.me()) == TransferStatus::Accepted {return Ok(());}
                snapshot.sender()
            };
            for entry in &mut entries {entry.prepare_share();}
            LoginRequest::validate_response(&entries).map_err(|error| error.to_string())?;
            for entry in entries {
                let nonce = Id::hash(&(invitation.id(), &entry));
                LoginTransfer::send_with_nonce(air, entry, recipient, nonce).await?;
            }
            invitation.send(TransferAction::Accept).confirmed().await
        }
        pub async fn decline(air: &Air, invitation: &mut Instance<PasswordInvitation>) -> Result<(), String> {
            {
                let snapshot = invitation.confirmed().ok_or("This invitation is still loading.")?;
                if snapshot.sender() == air.me() {return Err("You cannot handle your own invitation.".into());}
            }
            invitation.send(TransferAction::Decline).confirmed().await
        }
        pub fn validate(&self) -> Result<(), String> {
            if self.deleted() {return Err("This invite has been deleted.".into());}
            match self {
                PasswordInvitation::Login {entry, ..} => entry.validate(),
                PasswordInvitation::Request {subject, ..} => {
                    if LoginRequest::validate_subject(subject)?.as_str() != subject.as_str() {
                        return Err("This password request is invalid.".into());
                    }
                    Ok(())
                }
            }
        }
        fn link(&self, id: Id) -> InvitationLink {
            let token = match self {
                PasswordInvitation::Login {token, ..} | PasswordInvitation::Request {token, ..} => *token,
            };
            (self.sender(), id, token)
        }
        async fn publish(air: &Air, invitation: PasswordInvitation) -> Result<Instance<PasswordInvitation>, String> {
            invitation.validate()?;
            let invitation = air.instances::<PasswordInvitation>().create(invitation);
            let (_, _, token) = invitation.pending().link(invitation.id());
            PasswordInvitation::transport(
                ContractDelivery::publish(invitation.clone(), air.me(), token),
            ).await;
            Ok(invitation)
        }
        async fn transport<T: Send + 'static>(task: impl Future<Output = T> + Send + 'static) -> T {
            let (mut sender, receiver) = oneshot::channel();
            Services::spawn(Key::new::<PasswordInvitation>(&Id::random()), async move {
                tokio::select! {
                    _ = sender.closed() => {},
                    result = task => {let _ = sender.send(result);}
                }
            });
            receiver.await.unwrap()
        }
        fn check(&self, name: Name) -> Result<(), String> {
            self.validate()?;
            if name == self.sender() {return Err("You cannot handle your own invitation.".into());}
            if self.status(name) == TransferStatus::Declined {
                return Err("This invitation has already been declined.".into());
            }
            Ok(())
        }
    }
}

pub mod notifications {
    use pelican_chk::chk::{Air, Instance, Instances, Name};
    use pelican_chk::ramp::prism::service::Service;

    use crate::air::{
        invitations::PasswordInvitation, requests::{LoginRequest, RequestStatus}, sharing::LoginTransfer,
    };

    pub struct RequestNotifications(Instances<LoginRequest>, Air);
    impl Service for RequestNotifications {
        type Init = ();
        type Predicate = Instance<LoginRequest>;
        async fn init(air: Air, _: ()) -> Self {
            let requests = air.instances::<LoginRequest>();
            for request in requests.list().into_values() {
                air.start::<RequestSubscription>(request);
            }
            RequestNotifications(requests, air)
        }
        async fn predicate(&mut self) -> Self::Predicate { self.0.next().await }
        async fn handle(&mut self, request: Self::Predicate) {
            self.1.start::<RequestSubscription>(request);
        }
    }

    impl RequestNotifications {
        pub fn has_unread(air: &Air) -> bool {
            let me = air.me();
            air.instances::<LoginRequest>().list().into_values().any(|instance| {
                instance.confirmed().is_some_and(|request| request.needs_attention(me))
            }) || air.instances::<LoginTransfer>().list().into_values().any(|instance| {
                instance.confirmed().is_some_and(|transfer| transfer.needs_attention(me))
            }) || air.instances::<PasswordInvitation>().list().into_values().any(|instance| {
                instance.confirmed().is_some_and(|invitation| invitation.needs_attention(me))
            })
        }
    }

    struct RequestSubscription {
        request: Instance<LoginRequest>,
        me: Name,
        enabled: bool,
    }
    impl Service for RequestSubscription {
        type Init = Instance<LoginRequest>;
        type Predicate = bool;
        async fn init(air: Air, request: Self::Init) -> Self {
            let me = air.me();
            let enabled = RequestSubscription::should_notify(&request.pending(), me);
            request.notify(enabled);
            RequestSubscription {request, me, enabled}
        }
        async fn predicate(&mut self) -> bool {
            self.request.next().await;
            RequestSubscription::should_notify(&self.request.pending(), self.me)
        }
        async fn handle(&mut self, enabled: bool) {
            if enabled != self.enabled {
                self.request.notify(enabled);
                self.enabled = enabled;
            }
        }
    }
    impl RequestSubscription {
        fn should_notify(request: &LoginRequest, me: Name) -> bool {
            if request.validate().is_err() { return false; }
            if request.requester == me {
                request.status != RequestStatus::Denied
                    && !(request.status == RequestStatus::Responded && request.response_saved)
            } else {
                request.recipient == me
                    && matches!(request.status, RequestStatus::Pending | RequestStatus::Accepted)
            }
        }
    }
}
