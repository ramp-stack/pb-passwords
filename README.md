# Peanut Butter Passwords

A native password list and generator built with CHK and AIR. The app opens to
saved logins, with Contacts, Requests, and Profile tabs alongside them. The iOS display name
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
reuse CHK's profile setup and add Share and Request actions. The Profile tab uses
CHK's standard My Profile page to edit your photo, username, and About Me, with
your current avatar in the navigator.
Your Peanut Butter Name has Copy and Show QR Code; the QR page's native Share
action shares only that name.

Share from a login to choose contacts, or from a contact to choose saved logins.
Both use CHK's searchable selector and native review flow. Continue opens the
review, then Continue shares the selected copies, and the illustrated **Shared!** page appears after AIR confirms
all copies. CHK disables Continue while sending. Done returns to the original contact or login.

**Share Link** on the contact picker creates an invitation for that login.
The Requests page's **Create** bumper asks for the app or website first, then offers **Select Contact**
or **Create Link**, with descriptions explaining direct contact requests and links
you can send in any app. Both carry the entered name into their review; Back preserves
it when changing the delivery method. A request started from a contact keeps that
person selected. Sending a request or creating its link ends on an illustrated
success page. Done returns to the tab's home page without reopening the request
form. The link-created page has Copy, Show QR Code, and native Share actions;
creating a link does not mean it has been delivered. Active login invitations and
pending request links remain in Requests. Their `Display::cta()` actions reopen
the contact selector to share the same invitation with more people, or copy,
show a QR code, and share its link through the native share sheet. Contact sharing
queues the existing AIR invitation; it does not create a replacement invitation.
The Share Invite CTA shows known recipient names and refreshes after sharing.
Contact sends are recorded on the invitation; recipients who have handled its
link also appear. Native share-sheet recipients cannot be known until they use
the invitation. This needs the updated app to process the new share action.
Delete opens a confirmation, removes the invitation from Requests, and disables
opening, sharing, saving, and replying in updated PB Passwords clients. Previously
saved passwords and AIR's encrypted history are not erased. Deletion uses the
creator's declined status in the existing contract, without a data migration.
The **Open** bumper accepts pasted or scanned
invitations. Invitation networking uses Ramp’s background runtime;
the UI waits for publication before showing success.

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
`PBPasswords.entitlements` for `applinks:therampstack.com`. The live website page
has an **Open PB Passwords** action that converts the fragment to the custom-scheme
URL, plus **Copy Invitation** for opening it manually. On Mac, copy the link,
then use **Requests → Open → Paste Clipboard** in the app. If browser clipboard
access is unavailable, the website selects the complete link for manual copying.
It keeps the payload out of analytics, logs, and query parameters; the
website server never receives login contents or invitation tokens.

The website's Apple association includes this entry alongside Fig Files:

```json
{
  "appID": "RYYG6X8WK7.org.ramp.pickle-passwords",
  "paths": ["/pb-passwords/invite.html"]
}
```

The association is served at `/.well-known/apple-app-site-association` as JSON
without a redirect. The site's current CloudFront routing uses the S3 object at
`.well-known/apple-app-site-association/index.html`. Use the apex domain;
`www.therampstack.com` currently redirects. A provisioned build with the associated
domain entitlement is required. The invitation page and association were published
on November 21, 2026; Apple's CDN returns the matching PB Passwords entry.
Test universal links by tapping an invitation from another app, such as Messages
or Notes. Existing installations may need time to refresh their association cache;
the website's Open action also uses the registered custom scheme. The signed local
iOS development build includes the entitlement; the installed TestFlight build
still needs a device-level tap check.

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

Piston supplies the iOS scene configuration for Maverick apps automatically.
Maverick uses the local scene-capable winit fork; PB does not need its own scene
manifest. Both pieces are required for iOS 27 startup: an absent manifest causes
a launch crash, while an older windowing runtime leaves a blank screen.

## Assets

Website logos are inferred from a saved link or a recognizable login name,
including names such as “Ella's Gmail.” Logo requests omit passwords, usernames,
and private URL paths. One peanut illustration is the fallback. Artwork remains
on list rows; detail pages show the login data.

The app uses a dark theme, flat illustrations, a jar-vault app icon, and a
peanut-butter wordmark. The asset map is in
[assets/README.md](assets/README.md).
