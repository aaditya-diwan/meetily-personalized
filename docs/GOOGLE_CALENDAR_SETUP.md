# Google Calendar setup

Meetily reads your **primary** Google Calendar (read-only) so you can pick an upcoming meeting on the home screen. It uses an OAuth client from **your own** Google Cloud project; nothing goes through a Meetily server.

What is stored where:

| Item | Where |
| --- | --- |
| Client ID | `calendar.json` in the app's data folder |
| Client secret (optional) | Windows Credential Manager (`meetily-copilot` / `google-calendar-client-secret`) |
| Refresh token | Windows Credential Manager (`meetily-copilot` / `google-calendar-refresh-token`) |
| Picked meeting (title, times, attendees) | The app's SQLite database |

Google says a desktop app's client secret isn't really secret (anyone with the app could extract it). Meetily keeps it out of files anyway.

## 1. Create a Google Cloud project

1. Open <https://console.cloud.google.com/> and sign in with the Google account whose calendar you want to use.
2. Create a project (any name, e.g. `meetily-calendar`).

## 2. Enable the Google Calendar API

**APIs & Services → Library**, search for **Google Calendar API**, and click **Enable**.

If you skip this step, Meetily shows "The Google Calendar API isn't enabled in your Cloud project".

## 3. Configure the consent screen

1. **APIs & Services → OAuth consent screen** (also called **Google Auth Platform → Branding / Audience**).
2. User type: **External**. App name: anything, e.g. `Meetily (personal)`. Add your email as the support and developer contact.
3. **Scopes (Data access):** add `https://www.googleapis.com/auth/calendar.readonly`.
4. **Test users (Audience):** add your own Google account. While the app is in *Testing*, only test users can sign in.

Note: Google expires refresh tokens of apps in *Testing* after 7 days. When that happens, Meetily shows "Google Calendar access was removed. Reconnect"; click **Reconnect**. To avoid the weekly sign-in, publish the app to *In production* in the same screen. With only the read-only calendar scope for your own use, Google shows an "unverified app" warning that you can click through (**Advanced → Go to … (unsafe)**).

## 4. Create the OAuth client

1. **APIs & Services → Credentials → Create credentials → OAuth client ID** (or **Google Auth Platform → Clients → Create client**).
2. Application type: **Desktop app**. Name: anything.
3. Copy the **Client ID** and **Client secret**.

Desktop clients accept a loopback redirect (`http://127.0.0.1:<any port>`); no redirect URI needs to be registered.

## 5. Connect in Meetily

1. **Settings → Calendar**: paste the client ID and secret, then **Save**.
2. Click **Connect Google Calendar**. Your browser opens Google's sign-in page; choose your account and allow read-only calendar access.
3. The browser shows "Google Calendar is connected". Go back to Meetily; the home screen now offers **Pick from calendar**.

The sign-in gives up after 5 minutes. Cancelling it shows "You cancelled the Google sign-in".

## Disconnect or revoke

- **Settings → Calendar → Disconnect** revokes the token at Google and deletes it from Credential Manager.
- Revoking access at <https://myaccount.google.com/permissions> also works: the next time Meetily reads your calendar it deletes the stored token and asks you to reconnect.
