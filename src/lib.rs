use chk::{App, Assets, ChkTheme, Color, Context, Invitations, RootInfo, Theme};

mod air;
mod passphrase;
mod ui;
mod logo;

ramp::run!(chk::Application<PeanutButterPasswords>);

pub struct PeanutButterPasswords(ui::PasswordsApp);
impl App for PeanutButterPasswords {
    type DesignSystem = chk::PelicanUi;
    type Invitation = air::invitations::InvitationLink;
    fn name() -> String {"Peanut Butter Passwords".into()}
    fn new(ctx: &mut Context) -> Self {
        ctx.air.start::<air::notifications::RequestNotifications>(());
        Self(ui::PasswordsApp::new(ctx))
    }
    fn roots(&self, ctx: &mut Context, theme: &Theme, _: Option<&Invitations<Self::Invitation>>) -> Vec<RootInfo> {
        self.0.roots(ctx, theme)
    }
    fn invitations(&self, _: &mut Context) -> Option<Invitations<Self::Invitation>> {
        Some(self.0.invitations())
    }
    fn theme(&self) -> ChkTheme {ChkTheme::Dark(Color::from_hex("#E9BC7B", 255))}
    fn assets(&self) -> Assets {
        Assets::new(vec![include_dir::include_dir!("$CARGO_MANIFEST_DIR/resources")])
    }
}

#[cfg(any(target_os = "ios", target_arch = "wasm32"))]
pub fn main() {maverick_main()}
#[cfg(target_os = "android")]
pub fn main() {}
