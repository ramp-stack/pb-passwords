# Peanut Butter Passwords

A native password list and generator built with CHK and AIR. The app opens to
saved logins, with Contacts and Requests tabs alongside them. The iOS display name
is **PB Passwords**.

## Source

The app has five Rust source files:

- `src/lib.rs`: CHK app setup, roots, theme, assets, and platform startup.
- `src/ui.rs`: pages, native CHK forms/reviews, and contact/profile views.
- `src/logo.rs`: website-logo discovery/loading, URL validation, and native link opening.
- `src/air.rs`: private password storage, login sharing, password requests,
  and request notifications.
- `src/passphrase.rs`: random six-word password generation.

The executable and platform libraries share `src/lib.rs`. Like Orange, startup
uses `chk::Application` and implements `chk::App` directly.
CHK is the only direct UI dependency. Contacts use CHK's existing `Profile`
contract and profile editor, without a separate contact model or share counters.

## Login flow

**Add Password** opens a CHK form flow: App or website, Username, Password, Link,
then Notes. Each page has one input. Back preserves earlier entries; the final
Continue saves. Password is required, and field errors appear beside the input.
Creating a login shows a success page with Done.

The details page's edit icon opens CHK's standard edit page, like a contact or
group. All fields appear together. Save is enabled for valid changes and leaves
the saved page open. CHK handles unsaved edits. A Delete Password CTA below the
fields opens the existing deletion confirmation.

Generate and Paste sit on the Password page. Generate uses a dice icon and
produces six lowercase words separated by single spaces. There are no character
options. The dictionary is bundled locally; see
[assets/wordlist-notes.md](assets/wordlist-notes.md).

Passwords stay visible in forms and detail pages. Mobile uses the native keyboard.
The Passwords header opens search across login names and usernames. Copy actions
use CHK's standard clipboard handling.

## Sharing and requests

Add a contact by pasting or scanning their **Peanut Butter Name**. Contact pages
reuse CHK's profile setup and add Share and Request actions. The public-name page
has Copy and Show QR Code; the QR page's native Share action shares only that name.

Share from a login to choose contacts, or from a contact to choose saved logins.
Both use CHK's searchable selector and native review flow. Continue opens the
review, then Continue shares the selected copies, and the illustrated **Shared!** page appears after AIR confirms
all copies. CHK disables Continue while sending. Done returns to the original contact or login.

**Share Link** on the contact picker creates an invitation for that login.
**New Request** asks for the app or website first, then offers **Select Contact**
or **Create Link**. Both carry the entered name into their review; Back preserves
it when changing the delivery method. A request started from a contact keeps that
person selected. Each link can be copied, shown as a QR code, or shared through
the native share sheet. Pending request links remain in Requests and can be shared
again. The Requests header's link icon also accepts pasted or scanned invitations.

Opening a login invitation shows Save and Decline. A request invitation shows
Accept and Deny; Accept uses the existing password selector and review. Request
replies are private `LoginTransfer` copies sent only to the requester, never
passwords written into the invitation contract. Saved or handled invitations leave
the recipient's Requests list. Each person handles a link independently.

Sharing and requests use v2 contracts for the simplified login format. Earlier
beta shares and requests are left unopened; no migration runs. Both people need
the updated app to exchange logins. Saved logins and the account identity are unchanged.

Received logins appear in Requests and require an explicit Save. Incoming
requests provide Accept and Deny. Accept opens the searchable login selector;
Continue sends only the selected copies. Completed requests leave the list.
Responses to your own requests show separate login rows and require Save All.
Saved replies leave Requests, and retrying a save does not duplicate entries.

Only selected login copies are shared. The private list is never shared, and
editing a shared copy does not edit the sender's login. AIR contracts validate
ownership, recipients, and request status before changes are accepted. Saved
logins use AIR’s normal last-write behaviour.

## Platform configuration

The current signing bundle identifier is `org.ramp.pickle-passwords` for iOS
and macOS, with developer team `RYYG6X8WK7`. Piston retains the existing APNs
configuration and App Store Connect record. No previous-name migration or data
aliasing runs at startup.

CHK routes password-sharing and request invitations using these matching URLs:

```text
https://therampstack.com/pb-passwords/invite.html#invite=<sender>.<id>.<token>
pb-passwords://invite/<sender>/<id>/<token>
```

Both native bundles register the `pb-passwords` scheme and use
`PBPasswords.entitlements` for `applinks:therampstack.com`. The website page still
needs an explicit **Open PB Passwords** action that converts the fragment to the
custom-scheme URL. Keep the payload in the fragment and out of analytics, logs,
and query parameters; the website server must never receive login contents or tokens.

For HTTPS links to open the installed app, merge this entry into the website's
existing `applinks.details` array without removing other apps:

```json
{
  "appID": "RYYG6X8WK7.org.ramp.pickle-passwords",
  "paths": ["/pb-passwords/invite.html"]
}
```

Serve the association at `/.well-known/apple-app-site-association` as JSON without
a redirect. The site's current CloudFront routing also needs the S3 object at
`.well-known/apple-app-site-association/index.html`. Use the apex domain;
`www.therampstack.com` currently redirects. A provisioned build with the associated
domain entitlement is required. This app change does not publish the website.

Notifications use generic text, never credentials or requested service names.
The current AIR transport can notify about updates to known requests; brand-new
requests arrive when the app opens. Native delivery still needs device validation.

## Run and check

```sh
cargo piston dev macos --locked
cargo piston dev ios --simulator --locked
cargo clippy --locked --all-targets --no-deps -- -D warnings
cargo check --locked --all-targets
cargo build --locked --bin peanut-butter-passwords
```

Development commands do not publish the app. Apple device builds require Xcode
and signing credentials. CHK and Ramp use sibling path dependencies while developing these crates together.
The canonical coding guide is `../ramp/STYLE_GUIDE.md`; its compact formatting
rules take precedence over default rustfmt output. Platform code intentionally
stays in `logo.rs`, and the shared executable/library entrypoint stays in `lib.rs`,
as the project's chosen exceptions.

## Assets

Website logos are inferred from a saved link or a recognizable login name,
including names such as “Ella's Gmail.” Logo requests omit passwords, usernames,
and private URL paths. One peanut illustration is the fallback. Artwork remains
on list rows; detail pages show the login data.

The app uses a dark theme, flat illustrations, a jar-vault app icon, and a
peanut-butter wordmark. The asset map is in
[assets/README.md](assets/README.md).
