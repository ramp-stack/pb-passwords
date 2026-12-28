# Peanut Butter Passwords

A native password list and generator built with CHK and AIR. The app opens to
saved logins, with Contacts, Requests, and Profile tabs alongside them. The iOS display name
is **PB Passwords**.

## Source

- `src/main.rs` launches the library through `pelican_chk::binary!(main)`, just like Orange.
- `src/lib.rs` defines `PeanutButterPasswords`, implements `chk::App`, and registers
  the app with `pelican_chk::run!`. Its page methods return `Activity`.
- `src/air.rs` contains the AIR contracts, six-word password generator, sharing,
  invitations, requests, and notifications. The contracts supply list items and selectors.
- `src/logo.rs` finds and loads logos from the App/Website field.

The only direct UI dependency is `pelican-chk`. The app uses its CHK re-export.
Contacts use CHK's existing `Profile` contract and profile editor.

## Login flow

**Add Password** generates a six-word password, adds it to the list, and opens
its details immediately. No typing or confirmation is required. Going back
keeps the generated password. If both Username and App/Website are blank, the
list shows **Generated Password** with the password visible underneath. Adding
either name removes the password from the list row.

The details page shows Username, Password, App/Website, and Notes in that order.
Save applies edits. Share in the header uses the saved login. Delete Password
below the fields opens a confirmation. Shared login previews are read-only.

Each field has Copy and Paste. Copy uses the current text, including unsaved edits.
The Password field adds Generate on the same row. Each tap fills the field with
six lowercase words separated by single spaces. You can edit them before saving.
The dictionary is bundled locally. See
[assets/wordlist-notes.md](assets/wordlist-notes.md).

Passwords stay visible in forms and detail pages. Mobile uses the native keyboard.
The Passwords header opens search across login names and usernames.

## Sharing and requests

Add a contact by pasting or scanning their **AirName**. Contact pages
reuse CHK's profile setup and add Share and Request actions. The Profile tab uses
CHK's standard My Profile page to edit your photo, username, and About Me, with
your current avatar in the navigator.
Tap your profile photo to choose one of ten illustrated characters or upload a photo.
You can copy your AirName or show its QR code. The Share action on the QR page
shares only your AirName.

Share from a login to choose contacts, or from a contact to choose saved logins.
Both use CHK's searchable selector. Continue opens the review, then Share sends
the selected copies. The illustrated **Shared!** page appears after AIR confirms
all copies. CHK disables submission while sending. Done returns home.

**Share Link** on the contact picker creates an invitation for that login.
The Requests page's **Create** bumper asks for the app or website first, then offers **Select Contact**
or **Create Link**, with descriptions explaining direct contact requests and links
you can send in any app. Both carry the entered name into their review; Back preserves
it when changing the delivery method. A request started from a contact keeps that
person selected. Sending a request or creating its link ends on an illustrated
success page. Done returns to the tab's home page without reopening the request
form. The link-created page has Copy, Show QR Code, and native Share actions;
creating a link does not mean it has been delivered. Active login invitations and
pending request links remain in Requests. Their `Display::data()` actions reopen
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

The CHK app's `open_link` hook and pelican-chk route password-sharing and request
invitations using these matching URLs:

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
Follow `../ramp/STYLE_GUIDE.md` for formatting and code organization.

### Current CHK migration limitations

- New passwords and edits appear locally while AIR confirms them in the background.
  Deleting, sharing, and importing logins wait for confirmation before reporting success.
- Website logos appear on the next page refresh after their download finishes.
- The Requests tab badge catches up on navigation; PB-specific arrivals do not
  refresh that badge while another tab is active.
- Completing a request or invitation on another device updates its displayed
  data but can leave its original action buttons visible until reopening it.
  AIR still rejects invalid actions.
- macOS does not deliver automatic invitation links through its current native
  adapter. Use **Requests → Open** to paste or scan a link. iOS link routing is
  wired through the existing app-link API.

Piston supplies the iOS scene configuration for Maverick apps automatically.
Maverick uses the local scene-capable winit fork; PB does not need its own scene
manifest. Both pieces are required for iOS 27 startup: an absent manifest causes
a launch crash, while an older windowing runtime leaves a blank screen.

## Assets

Website logos come from a domain or recognizable name in App/Website, including
names such as “Ella's Gmail.” Logo requests omit passwords, usernames, and
private URL paths. The peanut illustration is the fallback on list rows.

The app uses a dark theme, flat illustrations, a jar-vault app icon, and a
peanut-butter wordmark. The asset map is in
[assets/README.md](assets/README.md).
