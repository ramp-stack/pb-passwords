use chk::design_system::AvatarValue;
use chk::profiles::Profile;
use chk::{
    Action, ActionItem, AvatarContent, AvatarIconStyle, Bumper, Context, Display, Flow, Form,
    FormAction, FormComplete, FormItem, FormValidState, FormValues, Icons, Item, ListItem, Number,
    Offset, Page, PageType, Review, Root, RootInfo, Selector, Theme, ContractWatch, Invitations,
    ListWatch, Watcher,
};
use ramp::prism::air::{Instance, Name};
use uuid::Uuid;

use std::{collections::BTreeSet, future::Future};

use crate::air::{
    Entry, PasswordStore,
    invitations::{InvitationLink, PasswordInvitation},
    requests::{self, LoginRequest, RequestStatus},
    sharing::{LoginTransfer, TransferStatus},
};

use crate::logo::SiteLogos;

#[derive(Clone)]
pub struct PasswordsApp {
    session: PasswordStore,
    logos: SiteLogos,
    name: Name,
}
impl PasswordsApp {
    pub fn new(ctx: &mut Context) -> Self {
        ctx.air.instances::<LoginTransfer>();
        ctx.air.instances::<PasswordInvitation>();
        Self {
            session: PasswordStore::new(&ctx.air),
            logos: SiteLogos::default(),
            name: ctx.air.me(),
        }
    }
    pub fn roots(&self, ctx: &mut Context, theme: &Theme) -> Vec<RootInfo> {
        let requests_badge = self.requests_badge(ctx);
        let mut profile = Root::profile(ctx, &chk::ContactInvitations::default());
        let Page::Static(page) = &mut profile.0 else {unreachable!()};
        let PageType::Edit {display, ..} = page.as_mut() else {unreachable!()};
        *display = vec![PasswordsApp::name_item(self.name)];
        let avatar = AvatarValue::watch(Profile::me(ctx), async |profile| {profile.next().await;},
            |profile| profile.pending().avatar.clone());
        vec![
            RootInfo::icon(ctx, theme, Icons::Credential, "Passwords", Root::custom(self.home()), 0.0),
            RootInfo::icon(ctx, theme, Icons::Group, "Contacts", Root::custom(self.contacts()), 0.0),
            RootInfo::icon(
                ctx, theme, Icons::Send, "Requests", Root::custom(self.requests_page()), requests_badge,
            ),
            RootInfo::avatar(ctx, theme, avatar, "Profile", profile, 0.0),
        ]
    }

    pub fn requests_badge(&self, ctx: &Context) -> Number {
        let me = self.name;
        Number::watch((
            ListWatch::new(ctx.air.instances::<LoginRequest>()),
            ListWatch::new(ctx.air.instances::<LoginTransfer>()),
            ListWatch::new(ctx.air.instances::<PasswordInvitation>()),
        ), async |watchers| {watchers.next().await;}, move |watchers, _| {
            let requests = watchers.0.snapshot().iter().filter(|instance| {
                instance.confirmed().is_some_and(|request| request.needs_attention(me))
            }).count();
            let transfers = watchers.1.snapshot().iter().filter(|instance| {
                instance.confirmed().is_some_and(|transfer| transfer.needs_attention(me))
            }).count();
            let invitations = watchers.2.snapshot().iter().filter(|instance| {
                instance.confirmed().is_some_and(|invitation| invitation.needs_attention(me))
            }).count();
            (requests + transfers + invitations) as f64
        })
    }

    pub fn invitations(&self) -> Invitations<InvitationLink> {
        let app = self.clone();
        Invitations::new(PasswordsApp::invitation_url, PasswordsApp::parse_invitation,
            move |_, link| app.open_invitation(link))
    }
    fn entry(&self, id: &str) -> Result<Entry, String> {
        self.session.entries().into_iter().find(|entry| entry.id == id)
            .ok_or_else(|| "This login no longer exists.".into())
    }
    fn home(&self) -> Page {
        let app = self.clone();
        Page::watching(
            (ContractWatch::new(self.session.instance()), self.logos.clone()),
            move |_: &mut Context, theme: &Theme, (_, ())| {
                let mut items = vec![];
                let entries = app.session.entries();
                let rows = entries.iter().map(|entry| app.login_row(entry, theme,
                    Some(Action::flow(Flow(vec![app.details(entry.id.clone())]))),
                )).collect();
                // if entries.is_empty() {
                //     items.push(Display::image("illustrations/peanut-vault", 96.0));
                // }
                items.push(Display::list(
                    None, rows,
                    Some("No passwords yet.\nAdd your first password."),
                ));
                let search_app = app.clone();
                let editor = app.clone();
                PageType::root(
                    "Passwords", vec![], items,
                    Some((
                        Icons::Search,
                        Action::deferred_flow(move |_: &mut Context, theme: &Theme| {
                            search_app.search_passwords(theme)
                        }),
                    )),
                    Some((
                        "Add password".into(),
                        Action::deferred_flow(move |_: &mut Context, theme: &Theme| {
                            editor.editor(Entry::default(), theme)
                        }),
                    )), None,
                )
            },
        )
    }
    fn details(&self, id: String) -> Page {
        let app = self.clone();
        Page::watching(ContractWatch::new(self.session.instance()), move |_: &mut Context, _: &Theme, _| {
            let entry = match app.entry(&id) {
                Ok(entry) => entry,
                Err(error) => return Self::message("Login details", &error),
            };
            let items = entry.items(true);
            let (edit, share, share_id) = (app.clone(), app.clone(), id.clone());
            PageType::display("Login details", items, Some((
                Icons::Edit, Action::deferred_flow(move |_, theme| edit.editor(entry.clone(), theme)),
            )), Bumper::custom("Share", Action::deferred_flow(move |ctx, theme| {
                share.share_login(ctx, share_id.clone(), theme)
            })), Offset::Start)
        })
    }

    fn editor(&self, entry: Entry, _theme: &Theme) -> Flow {
        let password_id = Uuid::new_v4();
        let creating = entry.id.is_empty();
        let display = if creating {vec![]} else {vec![Display::cta(
            "Delete password", None, "", vec![ActionItem::new(
                Action::flow(self.delete_login(entry.id.clone())), "Delete", Icons::Delete,
            )],
        )]};
        let inputs = [
            ("title", "App or website", &entry.title, 256),
            ("username", "Username", &entry.username, 4096),
            ("password", "Password", &entry.password, 4096),
            ("url", "Link (optional)", &entry.url, 2048),
            ("notes", "Notes (optional)", &entry.notes, 16384),
        ].into_iter()
        .map(|(id, label, value, limit)| {
            let actions = match id {
                "password" => Some(vec![
                    FormAction::Paste,
                    FormAction::Custom(ActionItem::new(
                        Action::custom(move |ctx: &mut Context, theme: &Theme| {
                            (Action::set_text(password_id, Entry::generate_password()).get())(
                                ctx, theme,
                            );
                        }),
                        "Generate",
                        Icons::Infinite,
                    )),
                ]),
                _ => None,
            };
            let mut touched = !value.is_empty();
            FormItem::text_with_preset(
                id, if id == "password" {password_id} else {Uuid::new_v4()}, label, value, actions,
                move |_: &mut Context, value: String| {
                    touched |= !value.is_empty();
                    if id == "password" && value.is_empty() {
                        return if touched {
                            FormValidState::InvalidWithData("Enter a password.".into())
                        } else {
                            FormValidState::Invalid
                        };
                    }
                    if value.len() > limit {
                        return FormValidState::InvalidWithData(format!(
                            "Use {limit} characters or fewer."
                        ));
                    }
                    if id == "url" && !value.trim().is_empty() {
                        return FormValidState::from(SiteLogos::web_url(&value).map(|_| String::new()));
                    }
                    FormValidState::Valid
                },
            )
        }).collect();
        let app = self.clone();
        let submit = move |_: &mut Context, values: &FormValues| {
            let mut saved = entry.clone();
            saved.title = values.text("title").unwrap().into();
            saved.username = values.text("username").unwrap().into();
            saved.password = values.text("password").unwrap().into();
            saved.url = values.text("url").unwrap().into();
            saved.notes = values.text("notes").unwrap().into();
            saved.title = saved.title();
            let mut store = app.session.clone();
            PasswordsApp::pending(async move {
                store.save(saved).await?;
                Ok(if creating {
                    FormComplete::Next(PasswordsApp::success("login-saved", "Login created"))
                } else {FormComplete::None})
            })
        };
        if creating {
            Flow::from_form(Form::flow(inputs, None, None, Box::new(submit)))
        } else {
            Flow(vec![Page::Static(Box::new(PageType::edit(
                "Edit login", None, inputs, display, Box::new(submit),
            )))])
        }
    }
    fn delete_login(&self, id: String) -> Flow {
        let app = self.clone();
        Flow(vec![Self::screen("Delete password?", vec![], Bumper::double(
            "Delete", Action::custom(move |ctx: &mut Context, theme: &Theme| {
                let (mut store, id) = (app.session.clone(), id.clone());
                FormComplete::Next(Self::progress("Deleting login…")).run(ctx, theme);
                Self::pending(async move {
                    store.delete(&id).await?;
                    Ok(FormComplete::Action(Action::custom(|ctx: &mut Context, theme: &Theme| {
                        for _ in 0..3 {Self::done(ctx, theme);}
                    })))
                }).run(ctx, theme);
            }), "Cancel", Action::None,
        ))])
    }

    fn contacts(&self) -> Page {
        let app = self.clone();
        Page::watching(ListWatch::<Profile>::default(), move |ctx: &mut Context, _: &Theme, _| {
            let rows = app.contact_items(ctx).into_iter().map(|(row, _)| row).collect();
            let add = app.clone();
            PageType::root("Contacts", vec![], vec![Display::list(
                None, rows, Some("Add a contact or share a login to get started."),
            )], None,
                Some(("Add contact".into(), Action::deferred_flow(move |_, theme| {
                    add.add_contact(theme)
                }))), None)
        })
    }

    fn add_contact(&self, _theme: &Theme) -> Flow {
        let mut form = Form::new_contact(&chk::ContactInvitations::default());
        let app = self.clone();
        let Form::Flow {on_submit, ..} = &mut form else {unreachable!()};
        *on_submit = Box::new(move |ctx: &mut Context, values: &FormValues| {
            let name = values.text("airname").unwrap().trim().parse().unwrap();
            Profile::from_name(ctx, name);
            FormComplete::Next(app.contact(name))
        });
        Flow::from_form(form)
    }

    fn share_login(&self, ctx: &mut Context, id: String, theme: &Theme) -> Flow {
        let selector_id = Uuid::new_v4();
        let actions = vec![
            FormAction::Custom(ActionItem::new(
                Action::flow(self.add_share_contact(theme, selector_id)), "New contact", Icons::Add,
            )),
            FormAction::Custom(ActionItem::new(
                Action::flow(self.share_link(id.clone())), "Share link", Icons::Link,
            )),
        ];
        let items = self.contact_items(ctx);
        self.share_picker_flow(
            ctx, theme,
            FormItem::selection("selection", "Share login", Selector::new(
                selector_id, "contact name", items, usize::MAX, actions, false, false,
            )),
            ShareFrom::Login(id),
        )
    }
    fn contact_items(&self, ctx: &mut Context) -> Vec<(ListItem, String)> {
        let mut items = ctx.air.instances::<Profile>().list().into_values()
            .filter_map(|instance| {
                let profile = instance.pending();
                let name = profile.name.filter(|name| *name != self.name)?;
                Some((
                    ListItem::avatar(
                        profile.avatar.clone(), &profile.username, &profile.name(), None,
                        Some(Action::flow(Flow(vec![self.contact(name)]))), false, None,
                    ), name.to_string(),
                ))
            }).collect::<Vec<_>>();
        items.sort_by(|a, b| a.0.title.cmp(&b.0.title));
        items
    }
    fn add_share_contact(&self, theme: &Theme, selector_id: Uuid) -> Flow {
        Flow::from_form(Form::select_contact(
            &chk::ContactInvitations::default(), theme, selector_id, vec![self.name],
        ))
    }
    fn contact(&self, name: Name) -> Page {
        let app = self.clone();
        Page::watching(ListWatch::<Profile>::default(), move |ctx: &mut Context, theme: &Theme, _| {
            let profile = Profile::from_name(ctx, name);
            let mut page = Profile::profile_view(&chk::ContactInvitations::default(), ctx, theme, profile);
            let (share, request) = (app.clone(), app.clone());
            let actions = vec![
                ActionItem::new(Action::deferred_flow(move |ctx, theme| {
                    share.choose_logins(ctx, ShareFrom::Contact(name), theme)
                }), "Share", Icons::Send),
                ActionItem::new(Action::deferred_flow(move |_, _| {
                    request.request_form(Some(name))
                }), "Request", Icons::Credential),
            ];
            let PageType::Content {items, ..} = &mut page else {unreachable!()};
            for item in items {
                match item {
                    Item::Display(Display::Actions {..}) => {
                        *item = Item::Display(Display::cta("Passwords", None, "", actions.clone()));
                    }
                    Item::Display(Display::Cta {label, ..}) if label == "AirName" => {
                        *item = Item::Display(Self::name_item(name));
                    }
                    _ => {}
                }
            }
            page
        })
    }

    fn login_selector(&self, theme: &Theme, limit: usize) -> Result<Selector, String> {
        let entries = self.session.entries();
        if entries.is_empty() {return Err("You have no passwords to share.\nCreate a password to get started.".into());}
        let items = entries.iter().map(|entry| {
            (self.login_row(entry, theme, None), entry.id.clone())
        }).collect();
        Ok(Selector::new(Uuid::new_v4(), "passwords", items, limit, vec![], true, false))
    }

    fn search_passwords(&self, theme: &Theme) -> Flow {
        let selector = match self.login_selector(theme, 1) {
            Ok(selector) => selector,
            Err(error) => {
                return Flow(vec![Page::Static(Box::new(Self::message(
                    "Search passwords", &error,
                )))]);
            }
        };
        let app = self.clone();
        Flow::from_form(Form::flow(
            vec![FormItem::selection("Search passwords", "Search passwords", selector)],
            None, None,
            Box::new(move |_: &mut Context, values: &FormValues| {
                let ids = values.selection("Search passwords").unwrap();
                FormComplete::Next(app.details(ids[0].clone()))
            }),
        ))
    }
    fn choose_logins(&self, ctx: &mut Context, source: ShareFrom, theme: &Theme) -> Flow {
        let selector = match self.login_selector(theme, requests::MAX_RESPONSES) {
            Ok(selector) => selector,
            Err(error) => {
                return Flow(vec![Page::Static(Box::new(Self::message(
                    "Choose passwords", &error,
                )))]);
            }
        };
        self.share_picker_flow(
            ctx, theme,
            FormItem::selection("selection", "Choose passwords", selector),
            source,
        )
    }
    fn share_picker_flow(&self, ctx: &mut Context, theme: &Theme, picker: FormItem, source: ShareFrom) -> Flow {
        let (review_app, submit_app) = (self.clone(), self.clone());
        let (air, preview_theme) = (ctx.air.clone(), theme.clone());
        let review_source = source.clone();
        Flow::from_form(Form::flow(
            vec![picker],
            Some(Review::new("Share passwords", move |values: &FormValues| {
                let (ids, recipients) = review_source.selected(values);
                review_app.share_review(&air, &preview_theme, &ids, &recipients)
            })), None,
            Box::new(move |ctx: &mut Context, values: &FormValues| {
                let (ids, recipients) = source.selected(values);
                let entries = match submit_app.selected_entries(&ids) {
                    Ok(entries) => entries,
                    Err(error) => return FormComplete::Error(error),
                };
                let air = ctx.air.clone();
                let source = source.clone();
                Self::pending(async move {
                    if let ShareFrom::Invitation(mut invitation) = source {
                        PasswordInvitation::reply(&air, &mut invitation, entries).await?;
                    } else {
                        for recipient in &recipients {
                            for entry in &entries {
                                LoginTransfer::send(&air, entry.clone(), *recipient).await?;
                            }
                        }
                    }
                    Ok(FormComplete::Action(Action::custom(move |ctx: &mut Context, theme: &Theme| {
                        for recipient in &recipients {Profile::from_name(ctx, *recipient);}
                        FormComplete::Next(Self::success("passwords-shared", "Shared!")).run(ctx, theme);
                    })))
                })
            }),
        ))
    }

    fn selected_entries(&self, ids: &[String]) -> Result<Vec<Entry>, String> {
        ids.iter().map(|id| self.entry(id)).collect()
    }

    fn share_review(&self, air: &ramp::prism::air::Air, theme: &Theme, ids: &[String], recipients: &[Name]) -> Vec<Display> {
        let entries = match self.selected_entries(ids) {
            Ok(entries) => entries,
            Err(error) => return vec![Display::instructions(&error)],
        };
        let profiles = air.instances::<Profile>().list().into_values().collect::<Vec<_>>();
        let labels = recipients.iter().map(|name| (Self::contact_label(&profiles, *name), *name))
            .collect::<Vec<_>>();
        let to = labels.iter().map(|(label, name)| {
            if labels.iter().filter(|(other, _)| other == label).count() > 1 {
                format!("{label} ({})", Self::short_name(*name))
            } else {label.clone()}
        }).collect::<Vec<_>>().join("\n");
        let rows = entries.iter().map(|entry| self.login_row(entry, theme, Some(Action::flow(Flow(vec![
            Self::screen("Login details", entry.items(false), Bumper::Done),
        ]))))).collect();
        vec![Display::cta("To", Some(&to), "", vec![]), Display::list(Some("Logins"), rows, None)]
    }

    fn incoming(&self, transfer: Instance<LoginTransfer>) -> Page {
        let store = self.session.clone();
        Page::watching(ContractWatch::new(transfer), move |_: &mut Context, _: &Theme, instance| {
            let transfer = instance.confirmed().unwrap();
            let mut items = vec![Display::cta("From", Some(&transfer.sender.to_string()), "", vec![])];
            items.extend(transfer.entry.items(false));
            let bumper = if transfer.status != TransferStatus::Pending {Bumper::Done} else {
                let (store, saving, declining) = (store.clone(), instance.clone(), instance.clone());
                Bumper::double("Save", Action::custom(move |ctx: &mut Context, theme: &Theme| {
                    let (air, mut store, mut transfer) = (ctx.air.clone(), store.clone(), saving.clone());
                    FormComplete::Next(Self::progress("Saving login…")).run(ctx, theme);
                    Self::pending(async move {
                        LoginTransfer::receive(&air, &mut store, &mut transfer).await?;
                        Ok(FormComplete::Next(Self::success("login-saved", "Login saved")))
                    }).run(ctx, theme);
                }), "Decline", Action::custom(move |ctx: &mut Context, theme: &Theme| {
                    let (air, mut transfer) = (ctx.air.clone(), declining.clone());
                    Self::pending(async move {
                        LoginTransfer::decline(&air, &mut transfer).await?;
                        Ok(FormComplete::None)
                    }).run(ctx, theme);
                }))
            };
            PageType::display("Received login", items, None, bumper, Offset::Start)
        })
    }

    fn requests_page(&self) -> Page {
        let app = self.clone();
        Page::watching(
            (
                ListWatch::<LoginRequest>::default(), ListWatch::<LoginTransfer>::default(),
                ListWatch::<Profile>::default(), ListWatch::<PasswordInvitation>::default(),
            ),
            move |_: &mut Context, theme: &Theme, (requests, transfers, profiles, invitations)| {
                let received = transfers.into_iter().filter_map(|instance| {
                    let transfer = instance.confirmed()?;
                    transfer.needs_attention(app.name).then(|| transfer.entry.row(
                        PasswordsApp::login_avatar(theme),
                        Some(Action::flow(Flow(vec![app.incoming(instance.clone())]))),
                    ))
                }).collect::<Vec<_>>();
                let (incoming, sent): (Vec<_>, Vec<_>) = requests.into_iter().filter(|instance| {
                    instance.confirmed().is_some_and(|request| {
                        request.validate().is_ok()
                            && (request.requester == app.name || request.recipient == app.name)
                            && !request.response_saved
                            && !(request.recipient == app.name && request.status == RequestStatus::Responded)
                    })
                }).partition(|instance| instance.confirmed().unwrap().recipient == app.name);
                let mut items = vec![];
                for (title, rows) in [
                    ("Received logins", received),
                    ("Received", app.request_rows(&incoming, &profiles, theme)),
                    ("Sent", app.request_rows(&sent, &profiles, theme)),
                ] {
                    if !rows.is_empty() {items.push(Display::list(Some(title), rows, None));}
                }
                let links = invitations.into_iter().filter_map(|instance| {
                    let invitation = instance.confirmed()?;
                    if invitation.validate().is_err() {return None;}
                    let sender = invitation.sender();
                    if sender == app.name {
                        if matches!(&*invitation, PasswordInvitation::Request {..})
                            && invitation.answered() {return None;}
                    } else if invitation.status(app.name) != TransferStatus::Pending {return None;}
                    let from = if sender == app.name {"Anyone with the link".into()} else {
                        Self::contact_label(&profiles, sender)
                    };
                    Some(ListItem::avatar(
                        Self::request_avatar(theme), invitation.title(), &from, None,
                        Some(Action::flow(Flow(vec![app.invitation_page(instance.clone())]))),
                        invitation.needs_attention(app.name), None,
                    ))
                }).collect::<Vec<_>>();
                if !links.is_empty() {items.push(Display::list(Some("Invitations"), links, None));}
                if items.is_empty() {
                    items.push(Display::instructions("No requests yet.\nYou can make one below."));
                }
                let open = Action::flow(app.receive_link());
                let app = app.clone();
                PageType::root("Requests", vec![], items, None, Some((
                    "Create".into(), Action::deferred_flow(move |_, _| {
                        app.request_form(None)
                    }),
                )), Some(("Open".into(), open)))
            },
        )
    }

    fn request_form(&self, recipient: Option<Name>) -> Flow {
        let mut inputs = vec![PasswordsApp::request_subject()];
        if recipient.is_none() {
            inputs.push(FormItem::enumerator("request-method", "Send request", vec![
                ("Select contact", "Send a password request directly to someone in your contacts."),
                ("Create link", "Send a link in any app. They choose what to share in PB Passwords."),
            ]));
        }
        let app = self.clone();
        Flow::from_form(Form::flow(inputs, None, None,
            Box::new(move |_: &mut Context, values: &FormValues| {
                let subject = values.text("request-subject").unwrap().trim().to_owned();
                if recipient.is_none() && values.enumerator("request-method") == Some(1) {
                    return FormComplete::Action(Action::flow(app.request_link(subject)));
                }
                let app = app.clone();
                FormComplete::Action(Action::deferred_flow(move |ctx, theme| {
                    app.request_contacts(ctx, theme, subject.clone(), recipient)
                }))
            }),
        ))
    }

    fn request_contacts(&self, ctx: &mut Context, theme: &Theme, subject: String, recipient: Option<Name>) -> Flow {
        let mut inputs = vec![];
        if recipient.is_none() {
            let selector_id = Uuid::new_v4();
            let action = Action::flow(self.add_share_contact(theme, selector_id));
            let actions = vec![FormAction::Custom(ActionItem::new(action, "New contact", Icons::Add))];
            inputs.push(FormItem::selection("recipients", "Select contact", Selector::new(
                selector_id, "contact name", self.contact_items(ctx), usize::MAX, actions, false, false,
            )));
        }
        let targets = move |values: &FormValues| recipient.map_or_else(|| {
            chk::ContactInvitations::selected_recipients(values.selection("recipients").unwrap()).unwrap()
        }, |name| vec![name]);
        let air = ctx.air.clone();
        let requested = subject.clone();
        Flow::from_form(Form::flow(
            inputs,
            Some(Review::new("Confirm request", move |values: &FormValues| {
                let profiles = air.instances::<Profile>().list().into_values().collect::<Vec<_>>();
                let mut items = targets(values).iter().map(|name| Display::cta(
                    "To", Some(&PasswordsApp::contact_label(&profiles, *name)), &name.to_string(), vec![],
                )).collect::<Vec<_>>();
                items.push(Display::cta("App or website", Some(&requested), "", vec![]));
                items
            })), None,
            Box::new(move |ctx: &mut Context, values: &FormValues| {
                let (air, recipients) = (ctx.air.clone(), targets(values));
                let subject = subject.clone();
                PasswordsApp::pending(async move {
                    for recipient in recipients {
                        LoginRequest::send_request(&air, recipient, subject.clone()).await?;
                    }
                    Ok(PasswordsApp::request_complete(PasswordsApp::success(
                        "request-sent", &format!("Requested '{subject}'"),
                    ), recipient.is_some()))
                })
            }),
        ))
    }

    fn request_complete(page: Page, from_contact: bool) -> FormComplete {
        FormComplete::Return(Box::new(move |ctx: &mut Context, theme: &Theme| {
            let mut next = FormComplete::Next(page.clone());
            if from_contact {
                FormComplete::Return(Box::new(move |ctx: &mut Context, theme: &Theme| {
                    next.run(ctx, theme);
                })).run(ctx, theme);
            } else {next.run(ctx, theme);}
        }))
    }

    fn request_rows(&self, requests: &[Instance<LoginRequest>], profiles: &[Instance<Profile>], theme: &Theme) -> Vec<ListItem> {
        let mut requests = requests.to_vec();
        requests.sort_by(|a, b| {
            b.confirmed().unwrap().created_at.cmp(&a.confirmed().unwrap().created_at)
                .then_with(|| a.id().cmp(&b.id()))
        });
        requests.into_iter().map(|instance| {
            let request = instance.confirmed().unwrap();
            let incoming = request.recipient == self.name;
            let peer = if incoming {request.requester} else {request.recipient};
            let subtitle = format!("{} · {}", Self::contact_label(profiles, peer), request.status(self.name));
            let unread = request.needs_attention(self.name);
            ListItem::avatar(
                Self::request_avatar(theme), &request.title(), &subtitle, None,
                Some(Action::flow(Flow(vec![self.request_details(instance.clone())]))), unread, None,
            )
        }).collect()
    }

    fn request_details(&self, request: Instance<LoginRequest>) -> Page {
        let app = self.clone();
        Page::watching((ContractWatch::new(request), ListWatch::<Profile>::default()),
            move |_: &mut Context, theme: &Theme, (instance, profiles)| {
                let request = instance.confirmed().unwrap();
                let incoming = request.recipient == app.name;
                let peer = if incoming {request.requester} else {request.recipient};
                if !incoming && request.status != RequestStatus::Responded {
                    return PageType::display(
                        if request.status == RequestStatus::Denied {"Request denied"} else {"Password request"},
                        vec![
                            Display::image("illustrations/password-request", 96.0),
                            Display::cta("Requested", Some(&request.subject), "", vec![]),
                            Display::cta("To", Some(&Self::contact_label(&profiles, peer)), "", vec![]),
                        ], None, Bumper::Done, Offset::Start,
                    );
                }
                if incoming && request.status == RequestStatus::Responded {
                    return Self::success_type("passwords-shared", "Shared!");
                }
                if incoming && request.status == RequestStatus::Denied {
                    return Self::message("Request denied", "The request was denied.");
                }
                let mut items = vec![Display::cta(
                    "From", Some(&Self::contact_label(&profiles, peer)), &peer.to_string(), vec![],
                )];
                let mut bumper = Bumper::Done;
                if incoming {
                    items.push(Display::cta("App or website", Some(&request.subject), "", vec![]));
                    let (app, accepted, denied) = (app.clone(), instance.clone(), instance.clone());
                    bumper = Bumper::double("Accept", Action::custom(move |ctx: &mut Context, theme: &Theme| {
                        let (air, mut request) = (ctx.air.clone(), accepted.clone());
                        let (app, view) = (app.clone(), theme.clone());
                        FormComplete::Next(Self::progress("Accepting request…")).run(ctx, theme);
                        Self::pending(async move {
                            LoginRequest::accept(&air, &mut request).await?;
                            Ok(FormComplete::Next(app.select_response(request, &view)))
                        }).run(ctx, theme);
                    }), "Deny", Action::custom(move |ctx: &mut Context, theme: &Theme| {
                        let (air, mut request) = (ctx.air.clone(), denied.clone());
                        Self::pending(async move {
                            LoginRequest::deny(&air, &mut request).await?;
                            Ok(FormComplete::Next(Self::screen("Request denied", vec![
                                Display::confirmation_message("The request was denied."),
                            ], Bumper::Done)))
                        }).run(ctx, theme);
                    }));
                } else {
                    let rows = request.responses.iter().map(|entry| entry.row(
                        Self::login_avatar(theme), Some(Action::flow(Flow(vec![
                            Self::screen("Shared login", entry.items(false), Bumper::Done),
                        ]))),
                    )).collect();
                    items.push(Display::list(Some("Received logins"), rows, None));
                    if request.response_saved {
                        items.push(Display::instructions("These logins have been saved."));
                    } else {
                        let (store, saving) = (app.session.clone(), instance.clone());
                        let save = Action::custom(move |ctx: &mut Context, theme: &Theme| {
                            let (air, mut store) = (ctx.air.clone(), store.clone());
                            let mut request = saving.clone();
                            FormComplete::Next(Self::progress("Saving logins…")).run(ctx, theme);
                            Self::pending(async move {
                                LoginRequest::receive_response(&air, &mut store, &mut request).await?;
                                Ok(FormComplete::Next(Self::success(
                                    "login-saved", "The shared logins are saved.",
                                )))
                            }).run(ctx, theme);
                        });
                        bumper = Bumper::custom("Save all", save);
                    }
                }
                PageType::display("Password request", items, None, bumper, Offset::Start)
            },
        )
    }

    fn select_response(&self, instance: Instance<LoginRequest>, theme: &Theme) -> Page {
        let selector = match self.login_selector(theme, requests::MAX_RESPONSES) {
            Ok(selector) => selector,
            Err(error) => return Self::screen("Choose passwords", vec![Display::instructions(&error)], Bumper::Done),
        };
        let app = self.clone();
        Flow::from_form(Form::flow(
            vec![FormItem::selection("response-logins", "Choose passwords", selector)], None, None,
            Box::new(move |ctx: &mut Context, values: &FormValues| {
                let entries = match app.selected_entries(values.selection("response-logins").unwrap()) {
                    Ok(entries) => entries,
                    Err(error) => return FormComplete::Error(error),
                };
                let (air, mut instance) = (ctx.air.clone(), instance.clone());
                Self::pending(async move {
                    LoginRequest::respond(&air, &mut instance, entries).await?;
                    Ok(FormComplete::Action(Action::custom(move |ctx: &mut Context, theme: &Theme| {
                        Profile::from_name(ctx, instance.confirmed().unwrap().requester);
                        FormComplete::Next(Self::success("passwords-shared", "Shared!")).run(ctx, theme);
                    })))
                })
            }),
        )).0.remove(0)
    }

    fn share_link(&self, id: String) -> Flow {
        let app = self.clone();
        let entry = match self.entry(&id) {
            Ok(entry) => entry,
            Err(error) => return Flow(vec![Page::Static(Box::new(PasswordsApp::message("Share link", &error)))]),
        };
        Flow(vec![PasswordsApp::screen("Share link", vec![
            Display::cta("Login", Some(&entry.title), &entry.username, vec![]),
            Display::instructions("Anyone with this link can view and save this login."),
        ], Bumper::custom("Create link", Action::custom(move |ctx: &mut Context, theme: &Theme| {
            let entry = match app.entry(&id) {
                Ok(entry) => entry,
                Err(error) => return FormComplete::Error(error).run(ctx, theme),
            };
            let (air, app) = (ctx.air.clone(), app.clone());
            FormComplete::Next(PasswordsApp::progress("Preparing link…")).run(ctx, theme);
            PasswordsApp::pending(async move {
                let link = PasswordInvitation::share(&air, entry).await?;
                let invitation = air.instances::<PasswordInvitation>().list().remove(&link.1).unwrap();
                Ok(FormComplete::Next(app.invitation_page(invitation)))
            }).run(ctx, theme);
        })))])
    }
    fn request_link(&self, subject: String) -> Flow {
        let requested = subject.clone();
        let app = self.clone();
        Flow::from_form(Form::flow(
            vec![],
            Some(Review::new("Create request link", move |_: &FormValues| vec![
                Display::cta("Requested", Some(&requested), "", vec![]),
                Display::instructions("Anyone with this link can reply. Passwords are sent only to you."),
            ])), None,
            Box::new(move |ctx: &mut Context, _: &FormValues| {
                let (air, subject, app) = (ctx.air.clone(), subject.clone(), app.clone());
                PasswordsApp::pending(async move {
                    let link = PasswordInvitation::request(&air, subject.clone()).await?;
                    let invitation = air.instances::<PasswordInvitation>().list().remove(&link.1).unwrap();
                    let page = Page::watching((ContractWatch::new(invitation), ListWatch::<Profile>::default()),
                        move |_: &mut Context, _: &Theme, (invitation, profiles)| {
                            let mut items = vec![
                                Display::image("illustrations/request-sent", 180.0),
                                Display::confirmation_message("Request link created"),
                                Display::cta("Requested", Some(&subject), "", vec![]),
                            ];
                            items.extend(app.invitation_actions(invitation, &profiles));
                            PageType::display("", items, None, Bumper::Done, Offset::Center)
                        },
                    );
                    Ok(PasswordsApp::request_complete(page, false))
                })
            }),
        ))
    }
    fn invitation_url((sender, id, token): InvitationLink) -> String {
        format!("https://therampstack.com/pb-passwords/invite.html#invite={sender}.{id}.{token}")
    }
    fn parse_invitation(value: &str) -> Option<InvitationLink> {
        let value = value.trim();
        let (payload, separator) = if let Some(payload) = value.strip_prefix(
            "https://therampstack.com/pb-passwords/invite.html#invite=",
        ) {(payload, '.')} else {(value.strip_prefix("pb-passwords://invite/")?, '/')};
        let parts = payload.split(separator).collect::<Vec<_>>();
        let [sender, id, token] = parts.as_slice() else {return None;};
        let link: InvitationLink = (sender.parse().ok()?, id.parse().ok()?, token.parse().ok()?);
        (link.0.to_string() == *sender && link.1.to_string() == *id && link.2.to_string() == *token)
            .then_some(link)
    }
    fn receive_link(&self) -> Flow {
        let app = self.clone();
        Flow::from_form(Form::flow(
            vec![FormItem::text(
                "invitation", Uuid::new_v4(), "Open invitation", "Invite link",
                Some(vec![FormAction::Paste, FormAction::ScanQRCode("Scan an invitation".into())]),
                |_: &mut Context, value: String| {
                    if value.trim().is_empty() {FormValidState::Invalid}
                    else if PasswordsApp::parse_invitation(&value).is_some() {FormValidState::Valid}
                    else {FormValidState::InvalidWithData("Enter a PB Passwords invitation link.".into())}
                },
            )], None, None,
            Box::new(move |_: &mut Context, values: &FormValues| {
                let link = PasswordsApp::parse_invitation(values.text("invitation").unwrap()).unwrap();
                FormComplete::Action(app.open_invitation(link))
            }),
        ))
    }
    fn open_invitation(&self, link: InvitationLink) -> Action {
        let app = self.clone();
        Action::custom(move |ctx: &mut Context, theme: &Theme| {
            (Action::flow(Flow(vec![PasswordsApp::progress("Opening invitation…")])).get())(ctx, theme);
            let (air, app) = (ctx.air.clone(), app.clone());
            PasswordsApp::pending(async move {
                let invitation = PasswordInvitation::receive(air, link).await?;
                Ok(FormComplete::Next(app.invitation_page(invitation)))
            }).run(ctx, theme);
        })
    }
    fn invitation_actions(&self, invitation: Instance<PasswordInvitation>, profiles: &[Instance<Profile>]) -> Vec<Display> {
        let url = PasswordsApp::invitation_url(invitation.pending().link(invitation.id()));
        let names = invitation.pending().recipients().iter()
            .map(|name| PasswordsApp::contact_label(profiles, *name)).collect::<Vec<_>>().join(", ");
        let shared = if names.is_empty() {"Not shared with contacts yet".into()} else {format!("Shared with {names}")};
        let qr = Page::Static(Box::new(PageType::display_qr_code("Invitation link", &url, "", true)));
        let (app, sharing) = (self.clone(), invitation.clone());
        vec![
            Display::cta("Share invite", Some(&shared), "Send to contacts or share the link in another app.", vec![
                ActionItem::new(Action::deferred_flow(move |ctx, theme| {
                    app.share_invitation(ctx, theme, sharing.clone())
                }), "Contacts", Icons::Group),
                PasswordsApp::copy_action("Copy", &url),
                ActionItem::new(Action::flow(Flow(vec![qr])), "Show QR code", Icons::QrCode),
                ActionItem::new(Action::share(&url), "Share link", Icons::Send),
            ]),
            Display::cta("Delete invite", None, "", vec![ActionItem::new(
                Action::flow(PasswordsApp::delete_invitation(invitation)), "Delete", Icons::Delete,
            )]),
        ]
    }
    fn share_invitation(&self, ctx: &mut Context, theme: &Theme, invitation: Instance<PasswordInvitation>) -> Flow {
        let selector_id = Uuid::new_v4();
        let actions = vec![FormAction::Custom(ActionItem::new(
            Action::flow(self.add_share_contact(theme, selector_id)), "New contact", Icons::Add,
        ))];
        let (air, title) = (ctx.air.clone(), invitation.pending().title().to_owned());
        Flow::from_form(Form::flow(
            vec![FormItem::selection("recipients", "Share invite", Selector::new(
                selector_id, "contact name", self.contact_items(ctx), usize::MAX, actions, false, false,
            ))],
            Some(Review::new("Share invite", move |values: &FormValues| {
                let profiles = air.instances::<Profile>().list().into_values().collect::<Vec<_>>();
                let recipients = chk::ContactInvitations::selected_recipients(
                    values.selection("recipients").unwrap(),
                ).unwrap();
                let to = recipients.iter().map(|name| PasswordsApp::contact_label(&profiles, *name))
                    .collect::<Vec<_>>().join("\n");
                vec![Display::cta("Invite", Some(&title), "", vec![]),
                    Display::cta("To", Some(&to), "", vec![])]
            })), None,
            Box::new(move |ctx: &mut Context, values: &FormValues| {
                let recipients = chk::ContactInvitations::selected_recipients(
                    values.selection("recipients").unwrap(),
                ).unwrap();
                let (air, mut invitation) = (ctx.air.clone(), invitation.clone());
                PasswordsApp::pending(async move {
                    PasswordInvitation::share_with(&air, &mut invitation, &recipients).await?;
                    Ok(FormComplete::Next(PasswordsApp::success("passwords-shared", "Invite shared")))
                })
            }),
        ))
    }
    fn delete_invitation(invitation: Instance<PasswordInvitation>) -> Flow {
        Flow(vec![PasswordsApp::screen("Delete invite?", vec![Display::instructions(
            "This invite will no longer work in PB Passwords. Passwords already saved will stay saved.",
        )], Bumper::double("Delete", Action::custom(move |ctx: &mut Context, theme: &Theme| {
            let (air, mut invitation) = (ctx.air.clone(), invitation.clone());
            FormComplete::Next(PasswordsApp::progress("Deleting invite…")).run(ctx, theme);
            PasswordsApp::pending(async move {
                PasswordInvitation::delete(&air, &mut invitation).await?;
                Ok(FormComplete::Return(Box::new(PasswordsApp::done)))
            }).run(ctx, theme);
        }), "Cancel", Action::None))])
    }
    fn invitation_page(&self, invitation: Instance<PasswordInvitation>) -> Page {
        let app = self.clone();
        Page::watching((ContractWatch::new(invitation), ListWatch::<Profile>::default()),
            move |_: &mut Context, _: &Theme, (instance, profiles)| {
                let invitation = instance.confirmed().unwrap();
                if invitation.deleted() {
                    return PasswordsApp::message("Invite deleted", "This invite has been deleted.");
                }
                let request = matches!(&*invitation, PasswordInvitation::Request {..});
                if invitation.sender() == app.name {
                    let mut items = vec![
                        Display::cta(if request {"Requested"} else {"Login"}, Some(invitation.title()), "", vec![]),
                    ];
                    items.extend(app.invitation_actions(instance.clone(), &profiles));
                    return PageType::display("Invitation", items, None, Bumper::Done, Offset::Start);
                }
                match invitation.status(app.name) {
                    TransferStatus::Accepted => return if request {
                        PasswordsApp::success_type("passwords-shared", "Shared!")
                    } else {PasswordsApp::success_type("login-saved", "Login saved")},
                    TransferStatus::Declined => return PasswordsApp::message(
                        if request {"Request denied"} else {"Invitation declined"},
                        if request {"The request was denied."} else {"This invitation was declined."},
                    ),
                    TransferStatus::Pending => {}
                }
                let mut items = vec![Display::cta("From", Some(&PasswordsApp::contact_label(
                    &profiles, invitation.sender(),
                )), "", vec![])];
                let (app, accepting, declining) = (app.clone(), instance.clone(), instance.clone());
                let accept = match &*invitation {
                    PasswordInvitation::Login {entry, ..} => {
                        items.extend(entry.items(false));
                        Action::custom(move |ctx: &mut Context, theme: &Theme| {
                            let (air, mut store, mut invitation) =
                                (ctx.air.clone(), app.session.clone(), accepting.clone());
                            FormComplete::Next(PasswordsApp::progress("Saving login…")).run(ctx, theme);
                            PasswordsApp::pending(async move {
                                PasswordInvitation::save(&air, &mut store, &mut invitation).await?;
                                Ok(FormComplete::Next(PasswordsApp::success("login-saved", "Login saved")))
                            }).run(ctx, theme);
                        })
                    }
                    PasswordInvitation::Request {subject, ..} => {
                        items.push(Display::cta("Requested", Some(subject), "", vec![]));
                        Action::deferred_flow(move |ctx, theme| {
                            app.choose_logins(ctx, ShareFrom::Invitation(accepting.clone()), theme)
                        })
                    }
                };
                let decline = Action::custom(move |ctx: &mut Context, theme: &Theme| {
                    let (air, mut invitation) = (ctx.air.clone(), declining.clone());
                    FormComplete::Next(PasswordsApp::progress("Declining invitation…")).run(ctx, theme);
                    PasswordsApp::pending(async move {
                        PasswordInvitation::decline(&air, &mut invitation).await?;
                        Ok(FormComplete::Next(PasswordsApp::screen(
                            if request {"Request denied"} else {"Invitation declined"}, vec![], Bumper::Done,
                        )))
                    }).run(ctx, theme);
                });
                PageType::display(if request {"Password request"} else {"Received login"}, items, None,
                    Bumper::double(if request {"Accept"} else {"Save"}, accept,
                        if request {"Deny"} else {"Decline"}, decline), Offset::Start)
            },
        )
    }

    fn copy_action(label: &str, value: &str) -> ActionItem {
        ActionItem::new_with_active(Action::copy(value), label, "Copied", Icons::Copy)
    }
    fn screen(title: &str, items: Vec<Display>, bumper: Bumper) -> Page {
        Page::Static(Box::new(PageType::display(title, items, None, bumper, Offset::Center)))
    }
    fn success_type(illustration: &str, text: &str) -> PageType {
        PageType::display("", vec![
            Display::image(&format!("illustrations/{illustration}"), 180.0),
            Display::confirmation_message(text),
        ], None, Bumper::Done, Offset::Center)
    }
    fn success(illustration: &str, text: &str) -> Page {
        Page::Static(Box::new(Self::success_type(illustration, text)))
    }
    fn pending(task: impl Future<Output = Result<FormComplete, String>> + 'static) -> FormComplete {
        FormComplete::pending(async move {task.await.unwrap_or_else(FormComplete::Error)})
    }
    fn login_row(&self, entry: &Entry, theme: &Theme, action: Option<Action>) -> ListItem {
        let avatar = self.logos.get(entry.title.as_str(), &entry.url)
            .unwrap_or_else(|| Self::login_avatar(theme));
        entry.row(avatar, action)
    }
    fn progress(message: &str) -> Page {
        Page::Static(Box::new(PageType::display("", vec![Display::instructions(message)],
            None, Bumper::None, Offset::Center)))
    }

    fn message(title: &str, message: &str) -> PageType {
        PageType::display(title, vec![
            Display::image("illustrations/peanut-vault", 96.0),
            Display::label(message)
        ], None, Bumper::Done, Offset::Center)
    }

    fn done(ctx: &mut Context, theme: &Theme) {
        FormComplete::Return(Box::new(|_: &mut Context, _: &Theme| {})).run(ctx, theme);
    }
    fn name_item(name: Name) -> Display {
        let name = name.to_string();
        let qr = Page::Static(Box::new(PageType::display_qr_code("Peanut Butter Name", &name, "", true)));
        Display::cta("Peanut Butter Name", Some(&name), "", vec![
            PasswordsApp::copy_action("Copy", &name),
            ActionItem::new(Action::flow(Flow(vec![qr])), "Show QR code", Icons::QrCode),
        ])
    }

    fn short_name(name: Name) -> String {
        let name = name.to_string();
        format!("{}…{}", &name[..10], &name[name.len() - 8..])
    }

    fn login_avatar(theme: &Theme) -> AvatarContent {
        theme.image("login-icons/peanut").map(AvatarContent::image)
            .unwrap_or_else(|| AvatarContent::icon(Icons::Credential, AvatarIconStyle::Brand))
    }
    fn request_subject() -> FormItem {
        FormItem::text(
            "request-subject", uuid::Uuid::new_v4(), "Request password", "App or website", None,
            |_: &mut Context, value: String| {
                if value.trim().is_empty() {
                    FormValidState::Invalid
                } else {
                    FormValidState::from(
                        LoginRequest::validate_subject(&value).map(|_| String::new()),
                    )
                }
            },
        )
    }
    fn contact_label(profiles: &[Instance<Profile>], name: Name) -> String {
        profiles.iter()
            .find_map(|profile| {
                let profile = profile.pending();
                (profile.name == Some(name)).then(|| profile.username.clone())
            }).filter(|label| !label.trim().is_empty()).unwrap_or_else(|| Self::short_name(name))
    }
    fn request_avatar(theme: &Theme) -> AvatarContent {
        theme.image("illustrations/password-request")
            .map(AvatarContent::image).unwrap_or_else(|| Self::login_avatar(theme))
    }
}

#[derive(Clone)]
enum ShareFrom {
    Login(String), Contact(Name), Invitation(Instance<PasswordInvitation>),
}

impl ShareFrom {
    fn selected(&self, values: &FormValues) -> (Vec<String>, Vec<Name>) {
        let keys = values.selection("selection").unwrap();
        match self {
            Self::Login(id) => (vec![id.clone()], chk::ContactInvitations::selected_recipients(keys).unwrap()),
            Self::Contact(name) => (keys.to_vec(), vec![*name]),
            Self::Invitation(invitation) => (keys.to_vec(), vec![invitation.pending().sender()]),
        }
    }
}

impl Entry {
    fn row(&self, avatar: AvatarContent, action: Option<Action>) -> ListItem {
        ListItem::avatar(avatar, self.title.as_str(), self.subtitle(), None, action, false, None)
    }

    fn subtitle(&self) -> &str {
        if !self.username.is_empty() && self.username != self.title.as_str() {
            &self.username
        } else {
            &self.url
        }
    }
    fn items(&self, copy: bool) -> Vec<Display> {
        [("App or website", &self.title), ("Username", &self.username),
            ("Password", &self.password), ("Link", &self.url), ("Notes", &self.notes)]
            .into_iter().filter(|(label, value)| !matches!(*label, "Link" | "Notes") || !value.is_empty())
            .map(|(label, value)| {
                let actions = match label {
                    "Username" | "Password" if copy => vec![PasswordsApp::copy_action("Copy", value)],
                    "Link" if copy => {
                        let url = value.clone();
                        vec![ActionItem::new(Action::custom(move |ctx: &mut Context, theme: &Theme| {
                            if let Err(error) = SiteLogos::web_url(&url).and_then(|url| SiteLogos::open_url(&url)) {
                                FormComplete::Error(error).run(ctx, theme);
                            }
                        }), "Open link", Icons::Link), PasswordsApp::copy_action("Copy link", value)]
                    }
                    _ => vec![],
                };
                Display::cta(label, Some(value), "", actions)
            }).collect()
    }

    fn title(&self) -> String {
        let label = if !self.title.trim().is_empty() {
            self.title.trim()
        } else if !self.username.trim().is_empty() {
            self.username.trim()
        } else if !self.url.trim().is_empty() {
            self.url.trim()
        } else {
            "Password"
        };
        let mut end = label.len().min(256);
        while !label.is_char_boundary(end) {end -= 1;}
        label[..end].to_owned()
    }
}

impl LoginRequest {
    fn title(&self) -> String {
        if self.status != RequestStatus::Responded {return self.subject.clone();}
        let mut seen = BTreeSet::new();
        let names = self.responses.iter().map(|entry| entry.title.as_str()).filter(|name| seen.insert(*name))
            .collect::<Vec<_>>();
        let mut title = names.iter().take(2).copied().collect::<Vec<_>>().join(", ");
        if names.len() > 2 {
            title.push_str(&format!(" + {} more", names.len() - 2));
        }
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
}
