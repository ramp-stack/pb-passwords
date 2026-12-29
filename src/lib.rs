use pelican_chk::chk::{profile::Profile, *};

use std::rc::Rc;

mod air;
use air::{
    invitations::PasswordInvitation, notifications::RequestNotifications,
    requests::{LoginRequest, REQUEST_IMAGE, RequestStatus}, sharing::{LoginTransfer, TransferStatus},
    storage::{Entry, PasswordContract, PasswordStore},
};
mod logo;
use logo::SiteLogos;

static SHARED: &[u8] = include_bytes!("../resources/illustrations/passwords-shared.png");
static SAVED: &[u8] = include_bytes!("../resources/illustrations/login-saved.png");
static REQUEST_SENT: &[u8] = include_bytes!("../resources/illustrations/request-sent.png");

pelican_chk::run!(PeanutButterPasswords);

#[derive(Clone, Default)]
pub struct PeanutButterPasswords {
    logos: SiteLogos,
}

impl App for PeanutButterPasswords {
    fn name() -> String {"Peanut Butter Passwords".into()}

    fn appearance() -> Appearance {Appearance::Dark(Color::from_hex("#E9BC7B", 255))}

    fn roots(&self, ctx: &Context) -> Vec<Root> {
        let air = ctx.air();
        air.start::<RequestNotifications>(());
        vec![
            Root::general("Passwords", "credential", false, self.home(ctx)),
            Root::general("Contacts", "group", false, self.contacts(ctx)),
            Root::general("Requests", "send", RequestNotifications::has_unread(&air), self.requests_page(ctx)),
            Root::identity("Profile", air.me(), false, self.profile(ctx, air.me())),
        ]
    }

    fn open_link(&self, value: &str) -> Option<Action> {
        let link = PasswordInvitation::parse(value)?;
        let app = self.clone();
        Some(Action::run_async("Open invitation", move |ctx| {
            let app = app.clone();
            async move {
                let invitation = PasswordInvitation::receive(ctx.air(), link).await?;
                Ok(Outcome::Open(app.invitation_page(&ctx, invitation)))
            }
        }))
    }
}

impl PeanutButterPasswords {
    fn home(&self, ctx: &Context) -> Activity {
        let logos = self.logos.clone();
        Activity::view(
            Some(Action::run("Add password", |ctx| {
                let id = PasswordStore::new(&ctx.air()).create()?;
                Ok(Outcome::Open(PeanutButterPasswords::details(ctx, id)))
            })),
            None,
            Some(vec![ctx.air().instances::<PasswordContract>().watch_all()]),
            move |ctx| {
                let search_logos = logos.clone();
                let search = Action::run("Search", move |ctx| Ok(Outcome::Open(Activity::search(
                    "Passwords", "Search passwords",
                    PasswordContract::rows(ctx, &search_logos, Some(PeanutButterPasswords::details)),
                    Some("No matching passwords.".into()),
                ))));
                ("Passwords".into(), Some(("search".into(), search, false)), vec![Display::list(
                    PasswordContract::rows(ctx, &logos, Some(PeanutButterPasswords::details)),
                    Some("No passwords yet.\nAdd your first password.".into()),
                )])
            },
        )
    }

    fn details(ctx: &Context, id: String) -> Activity {
        let saved_id = id.clone();
        Activity::view_and_edit(
            "Login details",
            Some(vec![ctx.air().instances::<PasswordContract>().watch_all()]),
            move |ctx| {
                let Ok(entry) = PasswordStore::new(&ctx.air()).entry(&id) else {
                    return (None, vec![Item::Display(Display::text("This login no longer exists."))]);
                };
                let sharing = id.clone();
                let share = Action::run("Share", move |ctx| {
                    PasswordStore::new(&ctx.air()).entry(&sharing)?;
                    Ok(Outcome::Open(PeanutButterPasswords::share_login(ctx, sharing.clone())))
                });
                let mut items = Vec::new();
                for (index, (label, text, limit)) in entry.fields().into_iter().enumerate() {
                    let mut actions = vec![
                        Action::text_input("Copy", "copy", |ctx, text| {
                            if !text.is_empty() {ctx.hardware.set_clipboard(&Data::Text(text));}
                            None
                        }),
                        Action::Paste,
                    ];
                    if index == 1 {
                        actions.push(Action::text_input("Generate", "infinite", |_, _| {
                            Some(Entry::generate_password())
                        }));
                    }
                    let validate: ValidateFn = Rc::new(move |value| {
                        if let Value::String(value) = value && value.len() > limit {
                            return Err(format!("Use {limit} characters or fewer."));
                        }
                        Ok(())
                    });
                    let get = Get::string(label, index == 1, actions, Some(validate));
                    items.push(Item::Edit(get, text.to_owned().into()));
                }
                items.push(Item::Display(Display::data("Delete password", "", vec![
                    ("delete", Action::open(
                        "Delete", "delete", PeanutButterPasswords::delete_login(id.clone()),
                    )),
                ])));
                (Some(("send".into(), share, false)), items)
            },
            move |ctx, values| {
                let mut store = PasswordStore::new(&ctx.air());
                let mut entry = store.entry(&saved_id)?;
                let fields = [&mut entry.username, &mut entry.password, &mut entry.title, &mut entry.notes];
                for (target, value) in fields.into_iter().zip(values) {
                    if let Value::String(value) = value {*target = value.clone();}
                }
                store.save(entry)
            },
        )
    }

    fn delete_login(id: String) -> Activity {
        Activity::view(Some(Action::run_async("Delete", move |ctx| {
            let id = id.clone();
            async move {
                PasswordStore::new(&ctx.air()).delete(&id).await?;
                Ok(Outcome::Back(2))
            }
        })), Some(Action::Cancel), None, |_| ("Delete password?".into(), None, vec![]))
    }

    fn contacts(&self, ctx: &Context) -> Activity {
        let app = self.clone();
        let new_contact = PeanutButterPasswords::new_contact(ctx, move |ctx, name| {
            Ok(Outcome::Open(app.profile(ctx, name)))
        });
        let app = self.clone();
        let profile = move |ctx: &Context, name| app.profile(ctx, name);
        Activity::view(
            Some(Action::open("New contact", "add_user", new_contact)), None,
            Some(vec![
                ctx.air().instances::<Profile>().watch_all(),
                ctx.air().instances::<profile::PublicProfile>().watch_all(),
            ]),
            move |ctx| {
                let open = profile.clone();
                let search = Action::run("Search", move |ctx| Ok(Outcome::Open(Activity::search(
                    "Contacts", "Search contacts",
                    Profile::search_items(ctx, open.clone()), None,
                ))));
                ("Contacts".into(), Some(("search".into(), search, false)), vec![Display::list(
                    Profile::contact_items(ctx, profile.clone()),
                    Some("No contacts yet.\nAdd a contact to share passwords.".into()),
                )])
            },
        )
    }

    fn profile(&self, ctx: &Context, name: Name) -> Activity {
        let sources = Some(vec![
            ctx.air().instances::<Profile>().watch_all(),
            ctx.air().instances::<profile::PublicProfile>().watch_all(),
        ]);
        let qr = Activity::view(None, None, None, move |_| (
            "AirName".into(), None, vec![Display::qr_code(name.to_string(), "")],
        ));
        let air_name = Display::data("AirName", name.to_string(), vec![
            ("copy", Action::copy_text(name.to_string())),
            ("qr_code", Action::open("Show QR code", "qr_code", qr)),
            ("send", Action::share_text(name.to_string())),
        ]);
        if name == ctx.air().me() {
            return Activity::view_and_edit("My Profile", sources, move |ctx| {
                let profile = Profile::me(ctx);
                (None, vec![
                    Item::Edit(
                        Get::avatar("Avatar", "profile", Some("avatars")), profile.avatar_image().into(),
                    ),
                    Item::Edit(Get::string("Username", true, vec![], None), profile.username.into()),
                    Item::Edit(Get::string("About me", false, vec![], None), profile.about.into()),
                    Item::Display(air_name.clone()),
                ])
            }, |ctx, values| Profile::save(ctx, ctx.air().me(), values));
        }
        let app = self.clone();
        Activity::view(None, None, sources, move |ctx| {
            let profile = Profile::get(ctx, name);
            let avatar = profile.avatar_image();
            let app = app.clone();
            (profile.username, None, vec![
                Display::avatar(avatar, "profile", None),
                Display::data("Passwords", "", vec![
                    ("send", Action::run("Share", move |ctx| {
                        Ok(Outcome::Open(app.choose_logins(ctx, ShareFrom::Contact(name))))
                    })),
                    ("credential", Action::run("Request", move |_| {
                        Ok(Outcome::Open(PeanutButterPasswords::request_form(Some(name))))
                    })),
                ]),
                Display::data(
                    "About me",
                    if profile.about.trim().is_empty() {"No bio yet.".into()} else {profile.about},
                    vec![],
                ),
                air_name.clone(),
            ])
        })
    }

    fn new_contact(ctx: &Context, finish: impl Fn(&Context, Name) -> Result<Outcome, String> + Clone + 'static) -> Activity {
        let resolve = |ctx: &Context, value: &str| {
            let name = value.trim().parse().map_err(|_| "Enter a valid AirName.")?;
            Profile::validate_contact(ctx, name)
        };
        let app = ctx.clone();
        let validate: ValidateFn = Rc::new(move |value| {
            if let Value::String(value) = value {resolve(&app, value)?;}
            Ok(())
        });
        let add = move |ctx: &Context, values: &[Value]| {
            if let Value::String(value) = &values[0] {
                let name = resolve(ctx, value)?;
                Profile::get(ctx, name);
                return finish(ctx, name);
            }
            Ok(Outcome::None)
        };
        let scan = Activity::collect(
            "Scan QR code", vec![Get::scan_qr("", Some(validate.clone()))], None, add.clone(),
        );
        Activity::collect("New contact", vec![Get::string("", true,
            vec![Action::Paste, Action::open("Scan QR code", "qr_code", scan)], Some(validate),
        )], Some("AirName".into()), add)
    }

    fn new_recipient(ctx: &Context) -> Activity {
        PeanutButterPasswords::new_contact(ctx, |ctx, name| {
            Profile::selectable_contacts(ctx, &[]).into_iter()
                .find(|item| item.id == Id::hash(&name)).map(Outcome::Select)
                .ok_or_else(|| "This contact is unavailable for sharing.".into())
        })
    }

    fn share_login(ctx: &Context, id: String) -> Activity {
        let contacts = LoginTransfer::contact_selector(
            ctx, PeanutButterPasswords::new_recipient(ctx),
            Some(PeanutButterPasswords::share_link(ctx, id.clone())),
        );
        Activity::collect("Share login", vec![contacts], None, move |ctx, values| {
            let recipients = Profile::selected(ctx, values[0].select());
            let entry = PasswordStore::new(&ctx.air()).entry(&id)?;
            Ok(Outcome::Open(PeanutButterPasswords::share_review(ctx, vec![entry], recipients, None)))
        })
    }

    fn choose_logins(&self, ctx: &Context, source: ShareFrom) -> Activity {
        Activity::collect("Choose passwords", vec![LoginRequest::selector(ctx, &self.logos)], None, move |ctx, values| {
            let entries = PasswordStore::new(&ctx.air()).selected(values[0].select())?;
            let (recipients, invitation) = match &source {
                ShareFrom::Contact(name) => (vec![*name], None),
                ShareFrom::Invitation(invitation) => {
                    (vec![invitation.pending().sender()], Some(invitation.clone()))
                }
            };
            Ok(Outcome::Open(PeanutButterPasswords::share_review(ctx, entries, recipients, invitation)))
        })
    }

    fn share_review(ctx: &Context, entries: Vec<Entry>, recipients: Vec<Name>, invitation: Option<Instance<PasswordInvitation>>) -> Activity {
        let to = recipients.iter().map(|name| Profile::username(&ctx.air(), *name))
            .collect::<Vec<_>>().join("\n");
        let image = Entry::peanut();
        let rows: Vec<_> = entries.iter().map(|entry| {
            entry.row(image.clone(), Some(Action::open(
                "Open", "credential", PeanutButterPasswords::preview(entry.clone()),
            )))
        }).collect();
        Activity::view(Some(Action::run_async("Share", move |ctx| {
            let (entries, recipients, invitation) = (entries.clone(), recipients.clone(), invitation.clone());
            async move {
                let air = ctx.air();
                if let Some(mut invitation) = invitation {
                    PasswordInvitation::reply(&air, &mut invitation, entries).await?;
                } else {
                    for recipient in &recipients {
                        for entry in &entries {LoginTransfer::send(&air, entry.clone(), *recipient).await?;}
                    }
                }
                for recipient in recipients {Profile::get(&ctx, recipient);}
                Ok(Outcome::Open(PeanutButterPasswords::success(SHARED, "Shared!")))
            }
        })), Some(Action::Cancel), None, move |_| ("Share passwords".into(), None, vec![
            Display::data("To", to.clone(), vec![]),
            Display::list(rows.clone(), None),
        ]))
    }

    fn incoming(ctx: &Context, instance: Instance<LoginTransfer>) -> Activity {
        let (saving, declining) = (instance.clone(), instance.clone());
        Activity::view(Some(Action::run_async("Save", move |ctx| {
            let (air, mut store, mut transfer) = (ctx.air(), PasswordStore::new(&ctx.air()), saving.clone());
            async move {
                LoginTransfer::receive(&air, &mut store, &mut transfer).await?;
                Ok(Outcome::Open(PeanutButterPasswords::success(SAVED, "Login saved")))
            }
        })), Some(Action::run_async("Decline", move |ctx| {
            let (air, mut transfer) = (ctx.air(), declining.clone());
            async move {
                LoginTransfer::decline(&air, &mut transfer).await?;
                Ok(Outcome::Back(1))
            }
        })), Some(vec![ctx.air().instances::<LoginTransfer>().watch_all()]), move |ctx| {
            let transfer = instance.pending();
            let sender = Profile::username(&ctx.air(), transfer.sender);
            let mut items = vec![Display::data("From", sender, vec![])];
            items.extend(transfer.entry.items());
            ("Received login".into(), None, items)
        })
    }

    fn preview(entry: Entry) -> Activity {
        Activity::view(Some(Action::run("Back", |_| Ok(Outcome::Back(1)))), None, None,
            move |_| ("Login details".into(), None, entry.items()))
    }

    fn success(illustration: &[u8], text: impl Into<String>) -> Activity {
        let (image, text) = (Image::read(illustration).unwrap(), text.into());
        Activity::view(Some(Action::Done), None, None, move |_| (String::new(), None, vec![
            Display::avatar(Some(image.clone()), "check", None), Display::text(text.clone()),
        ]))
    }

    fn share_link(ctx: &Context, id: String) -> Activity {
        let label = match PasswordStore::new(&ctx.air()).entry(&id) {
            Ok(entry) => entry.label().to_owned(),
            Err(error) => return Activity::view(Some(Action::Done), None, None,
                move |_| ("Share link".into(), None, vec![Display::text(error.clone())])),
        };
        Activity::view(Some(Action::run_async("Create link", move |ctx| {
            let id = id.clone();
            async move {
                let air = ctx.air();
                let entry = PasswordStore::new(&air).entry(&id)?;
                let invitation = PasswordInvitation::share(&air, entry).await?;
                Ok(Outcome::Open(PeanutButterPasswords::own_invitation(&ctx, invitation, None)))
            }
        })), None, None, move |_| ("Share link".into(), None, vec![
            Display::data("Login", label.clone(), vec![]),
            Display::text("Anyone with this link can view and save this login."),
        ]))
    }

    fn request_link(subject: String) -> Activity {
        let requested = subject.clone();
        Activity::view(Some(Action::run_async("Create link", move |ctx| {
            let subject = subject.clone();
            async move {
                let invitation = PasswordInvitation::request(&ctx.air(), subject).await?;
                Ok(Outcome::Open(PeanutButterPasswords::own_invitation(
                    &ctx, invitation, Some("Request link created"),
                )))
            }
        })), None, None, move |_| ("Create request link".into(), None, vec![
            Display::data("Requested", requested.clone(), vec![]),
            Display::text("Anyone with this link can reply. Passwords are sent only to you."),
        ]))
    }

    fn receive_link(&self) -> Activity {
        let validate: ValidateFn = Rc::new(|value| {
            if let Value::String(value) = value {
                PasswordInvitation::parse(value).ok_or("Enter a valid invitation link.")?;
            }
            Ok(())
        });
        let scan = Activity::collect("Scan QR code", vec![Get::scan_qr("", Some(validate.clone()))],
            None, |_, _| Ok(Outcome::None));
        let app = self.clone();
        Activity::collect_async("Open invitation", vec![Get::string("Invite link", true,
            vec![Action::Paste, Action::open("Scan QR code", "qr_code", scan)], Some(validate))],
            None, move |ctx, values| {
                let app = app.clone();
                async move {
                    if let Value::String(value) = &values[0] {
                        return app.open_link(value).ok_or("Enter a valid invitation link.")?.execute(&ctx).await;
                    }
                    Ok(Outcome::None)
                }
            },
        )
    }

    fn own_invitation(ctx: &Context, instance: Instance<PasswordInvitation>, confirmation: Option<&'static str>) -> Activity {
        let air = ctx.air();
        Activity::view(Some(Action::Done), None, Some(vec![
            air.instances::<PasswordInvitation>().watch_all(),
            air.instances::<Profile>().watch_all(),
            air.instances::<profile::PublicProfile>().watch_all(),
        ]), move |ctx| {
            let invitation = instance.confirmed().unwrap();
            if invitation.deleted() {
                return ("Invite deleted".into(), None, vec![Display::text("This invite has been deleted.")]);
            }
            let mut items = Vec::new();
            let title = if let Some(text) = confirmation {
                items.push(Display::avatar(Some(Image::read(REQUEST_SENT).unwrap()), "send", None));
                items.push(Display::text(text));
                String::new()
            } else {"Invitation".into()};
            let label = match &*invitation {
                PasswordInvitation::Request {..} => "Requested",
                PasswordInvitation::Login {..} => "Login",
            };
            items.push(Display::data(label, invitation.title(), vec![]));
            let names = invitation.recipients().iter().map(|name| Profile::username(&ctx.air(), *name))
                .collect::<Vec<_>>().join(", ");
            let shared = if names.is_empty() {
                "Not shared with contacts yet".into()
            } else {format!("Shared with {names}")};
            let url = invitation.url(instance.id());
            let qr_url = url.clone();
            let qr = Activity::view(None, None, None, move |_| (
                "Invitation link".into(), None, vec![Display::qr_code(qr_url.clone(), "")],
            ));
            let sharing = instance.clone();
            items.push(Display::data("Share invite", shared, vec![
                ("group", Action::run("Contacts", move |ctx| {
                    Ok(Outcome::Open(PeanutButterPasswords::share_invitation(ctx, sharing.clone())))
                })),
                ("copy", Action::copy_text(url.clone())),
                ("qr_code", Action::open("Show QR code", "qr_code", qr)),
                ("send", Action::share_text(url)),
            ]));
            items.push(Display::data("Delete invite", "", vec![("delete", Action::open(
                "Delete", "delete", PeanutButterPasswords::delete_invitation(instance.clone()),
            ))]));
            (title, None, items)
        })
    }

    fn share_invitation(ctx: &Context, invitation: Instance<PasswordInvitation>) -> Activity {
        let contacts = LoginTransfer::contact_selector(ctx, PeanutButterPasswords::new_recipient(ctx), None);
        Activity::collect("Share invite", vec![contacts], None, move |ctx, values| {
            let recipients = Profile::selected(ctx, values[0].select());
            let to = recipients.iter().map(|name| Profile::username(&ctx.air(), *name))
                .collect::<Vec<_>>().join("\n");
            let title = invitation.pending().title().to_owned();
            let sharing = invitation.clone();
            Ok(Outcome::Open(Activity::view(Some(Action::run_async("Share", move |ctx| {
                let (recipients, mut invitation) = (recipients.clone(), sharing.clone());
                async move {
                    PasswordInvitation::share_with(&ctx.air(), &mut invitation, &recipients).await?;
                    Ok(Outcome::Open(PeanutButterPasswords::success(SHARED, "Invite shared")))
                }
            })), Some(Action::Cancel), None, move |_| ("Share invite".into(), None, vec![
                Display::data("Invite", title.clone(), vec![]), Display::data("To", to.clone(), vec![]),
            ]))))
        })
    }

    fn delete_invitation(invitation: Instance<PasswordInvitation>) -> Activity {
        Activity::view(Some(Action::run_async("Delete", move |ctx| {
            let mut invitation = invitation.clone();
            async move {
                PasswordInvitation::delete(&ctx.air(), &mut invitation).await?;
                Ok(Outcome::Back(2))
            }
        })), Some(Action::Cancel), None, |_| ("Delete invite?".into(), None, vec![
            Display::text("This invite will no longer work in PB Passwords. Passwords already saved will stay saved."),
        ]))
    }

    fn invitation_page(&self, ctx: &Context, instance: Instance<PasswordInvitation>) -> Activity {
        let invitation = instance.confirmed().unwrap();
        if invitation.deleted() {
            return Activity::view(Some(Action::Done), None, None, |_| (
                "Invite deleted".into(), None, vec![Display::text("This invite has been deleted.")],
            ));
        }
        let request = matches!(&*invitation, PasswordInvitation::Request {..});
        if invitation.sender() == ctx.air().me() {
            return PeanutButterPasswords::own_invitation(ctx, instance.clone(), None);
        }
        let declined = if request {"Request denied"} else {"Invitation declined"};
        match invitation.status(ctx.air().me()) {
            TransferStatus::Accepted => return if request {
                PeanutButterPasswords::success(SHARED, "Shared!")
            } else {PeanutButterPasswords::success(SAVED, "Login saved")},
            TransferStatus::Declined => return Activity::view(Some(Action::Done), None, None,
                move |_| (declined.into(), None, vec![])),
            TransferStatus::Pending => {}
        }
        let (accepting, declining, viewing) = (instance.clone(), instance.clone(), instance.clone());
        let accept = if request {
            let app = self.clone();
            Action::run("Accept", move |ctx| Ok(Outcome::Open(app.choose_logins(
                ctx, ShareFrom::Invitation(accepting.clone()),
            ))))
        } else {
            Action::run_async("Save", move |ctx| {
                let mut invitation = accepting.clone();
                async move {
                    let air = ctx.air();
                    PasswordInvitation::save(&air, &mut PasswordStore::new(&air), &mut invitation).await?;
                    Ok(Outcome::Open(PeanutButterPasswords::success(SAVED, "Login saved")))
                }
            })
        };
        let decline = Action::run_async(if request {"Deny"} else {"Decline"}, move |ctx| {
            let mut invitation = declining.clone();
            async move {
                PasswordInvitation::decline(&ctx.air(), &mut invitation).await?;
                Ok(Outcome::Open(Activity::view(Some(Action::Done), None, None,
                    move |_| (declined.into(), None, vec![]))))
            }
        });
        Activity::view(Some(accept), Some(decline), Some(vec![
            ctx.air().instances::<PasswordInvitation>().watch_all(),
            ctx.air().instances::<Profile>().watch_all(),
            ctx.air().instances::<profile::PublicProfile>().watch_all(),
        ]), move |ctx| {
            let invitation = viewing.confirmed().unwrap();
            if invitation.deleted() {
                return ("Invite deleted".into(), None, vec![Display::text("This invite has been deleted.")]);
            }
            let sender = Profile::username(&ctx.air(), invitation.sender());
            let mut items = vec![Display::data("From", sender, vec![])];
            match &*invitation {
                PasswordInvitation::Login {entry, ..} => items.extend(entry.items()),
                PasswordInvitation::Request {subject, ..} => {
                    let image = Image::read(REQUEST_IMAGE).unwrap();
                    items.insert(0, Display::avatar(Some(image), "send", None));
                    items.push(Display::data("Requested", subject, vec![]));
                }
            }
            (if request {"Password request"} else {"Received login"}.into(), None, items)
        })
    }

    fn requests_page(&self, ctx: &Context) -> Activity {
        let air = ctx.air();
        let app = self.clone();
        Activity::view(
            Some(Action::open("Create", "add", PeanutButterPasswords::request_form(None))),
            Some(Action::open("Open", "link", self.receive_link())),
            Some(vec![
                air.instances::<LoginRequest>().watch_all(),
                air.instances::<LoginTransfer>().watch_all(),
                air.instances::<PasswordInvitation>().watch_all(),
                air.instances::<Profile>().watch_all(),
                air.instances::<profile::PublicProfile>().watch_all(),
            ]),
            move |ctx| {
                let requests = app.clone();
                let (incoming, sent) = LoginRequest::rows(ctx, move |ctx, request| requests.request_details(ctx, request));
                let invitations = app.clone();
                let sections = [
                    ("Received logins", LoginTransfer::rows(ctx, PeanutButterPasswords::incoming)),
                    ("Received", incoming), ("Sent", sent),
                    ("Invitations", PasswordInvitation::rows(ctx, move |ctx, invitation| {
                        invitations.invitation_page(ctx, invitation)
                    })),
                ].into_iter().filter(|(_, rows)| !rows.is_empty())
                    .map(|(title, rows)| (title.into(), rows)).collect();
                ("Requests".into(), None, vec![Display::sectioned_list(
                    sections, Some("No requests yet.\nYou can make one below.".into()),
                )])
            },
        )
    }

    fn request_form(recipient: Option<Name>) -> Activity {
        let mut inputs = vec![Get::string("App or website", true, vec![], Some(Rc::new(|value| {
            if let Value::String(subject) = value {LoginRequest::validate_subject(subject)?;}
            Ok(())
        })))];
        if recipient.is_none() {
            inputs.push(Get::choice("Send request", vec![
                ("Select contact", "Send a password request directly to someone in your contacts."),
                ("Create link", "Send a link in any app. They choose what to share in PB Passwords."),
            ]));
        }
        Activity::collect("Request password", inputs, None, move |ctx, values| {
            if let Value::String(subject) = &values[0] {
                let subject = LoginRequest::validate_subject(subject)?;
                return Ok(Outcome::Open(if recipient.is_none() && values[1].choice() == 1 {
                    PeanutButterPasswords::request_link(subject)
                } else {PeanutButterPasswords::request_contacts(ctx, subject, recipient)}));
            }
            Ok(Outcome::None)
        })
    }

    fn request_contacts(ctx: &Context, subject: String, recipient: Option<Name>) -> Activity {
        let mut items = vec![Item::Display(Display::data("Requested", subject.clone(), vec![]))];
        if let Some(recipient) = recipient {
            let to = Profile::username(&ctx.air(), recipient);
            items.push(Item::Display(Display::data("To", to, vec![])));
        } else {
            let picker = LoginTransfer::contact_selector(
                ctx, PeanutButterPasswords::new_recipient(ctx), None,
            );
            items.push(Item::Edit(picker, Value::Select(vec![])));
        }
        Activity::form_async(vec![("Send request".into(), items)], "Send request", move |ctx, values| {
            let recipients = recipient.map_or_else(
                || Profile::selected(&ctx, values[0].select()), |name| vec![name],
            );
            let (air, subject) = (ctx.air(), subject.clone());
            async move {
                for recipient in recipients {
                    LoginRequest::send_request(&air, recipient, subject.clone()).await?;
                }
                Ok(Outcome::Open(PeanutButterPasswords::success(
                    REQUEST_SENT, format!("Requested '{subject}'"),
                )))
            }
        })
    }

    fn request_details(&self, ctx: &Context, instance: Instance<LoginRequest>) -> Activity {
        let (incoming, status, saved) = {
            let request = instance.pending();
            (request.recipient == ctx.air().me(), request.status, request.response_saved)
        };
        let save_bumper = !incoming && status == RequestStatus::Responded && !saved;
        if incoming && status == RequestStatus::Responded {
            return PeanutButterPasswords::success(SHARED, "Shared!");
        }
        let saving = instance.clone();
        let save = Action::run_async("Save all", move |ctx| {
            let (mut store, mut request) = (PasswordStore::new(&ctx.air()), saving.clone());
            async move {
                LoginRequest::receive_response(&ctx.air(), &mut store, &mut request).await?;
                Ok(Outcome::Open(PeanutButterPasswords::success(SAVED, "Logins saved")))
            }
        });
        let (primary, secondary) = if incoming && status != RequestStatus::Denied {
            let (accepted, denied) = (instance.clone(), instance.clone());
            let app = self.clone();
            (Some(Action::run_async("Accept", move |ctx| {
                let (app, mut request) = (app.clone(), accepted.clone());
                async move {
                    LoginRequest::accept(&ctx.air(), &mut request).await?;
                    Ok(Outcome::Open(app.select_response(&ctx, request)))
                }
            })), Some(Action::run_async("Deny", move |ctx| {
                let mut request = denied.clone();
                async move {
                    LoginRequest::deny(&ctx.air(), &mut request).await?;
                    Ok(Outcome::Open(PeanutButterPasswords::success(REQUEST_IMAGE, "Request denied")))
                }
            })))
        } else if save_bumper {
            (Some(save.clone()), None)
        } else {(Some(Action::Done), None)};
        Activity::view(primary, secondary, Some(vec![
            ctx.air().instances::<LoginRequest>().watch_all(),
            ctx.air().instances::<Profile>().watch_all(),
            ctx.air().instances::<profile::PublicProfile>().watch_all(),
        ]), move |ctx| {
            let request = instance.pending();
            let title = if request.status == RequestStatus::Denied {"Request denied"} else {"Password request"};
            if request.status == RequestStatus::Responded && request.requester == ctx.air().me() {
                let image = Entry::peanut();
                let rows = request.responses.iter().enumerate().map(|(index, entry)| {
                    let mut row = entry.row(image.clone(), Some(Action::open(
                        "Open", "credential", PeanutButterPasswords::preview(entry.clone()),
                    )));
                    row.id = Id::hash(&(instance.id(), index as u64));
                    row
                }).collect();
                let actions = if !save_bumper && !request.response_saved {
                    vec![("check", save.clone())]
                } else {vec![]};
                return (title.into(), None, vec![
                    Display::data("From", Profile::username(&ctx.air(), request.recipient), actions),
                    Display::list(rows, None),
                ]);
            }
            let (label, peer) = if request.recipient == ctx.air().me() {
                ("From", request.requester)
            } else {("To", request.recipient)};
            (title.into(), None, vec![
                Display::avatar(Some(Image::read(REQUEST_IMAGE).unwrap()), "credential", None),
                Display::data("Requested", request.subject.clone(), vec![]),
                Display::data(label, Profile::username(&ctx.air(), peer), vec![]),
            ])
        })
    }

    fn select_response(&self, ctx: &Context, instance: Instance<LoginRequest>) -> Activity {
        Activity::collect_async("Choose passwords", vec![LoginRequest::selector(ctx, &self.logos)], None, move |ctx, values| {
            let mut request = instance.clone();
            async move {
                let air = ctx.air();
                let entries = PasswordStore::new(&air).selected(values[0].select())?;
                LoginRequest::respond(&air, &mut request, entries).await?;
                Ok(Outcome::Open(PeanutButterPasswords::success(SHARED, "Shared!")))
            }
        })
    }
}

enum ShareFrom {
    Contact(Name),
    Invitation(Instance<PasswordInvitation>),
}
