# Valo Discord bot: invite, set up, or run your own

[← Back to Requests and the Discord bot](admin-requests.md)

The Valo bot lets members of a Discord server request movies and series with `/film` and `/serie`.
Each request goes to **that Discord server's own Valo media server**, where an admin approves, denies or
marks it available in the Valo app. The bot then tells the requester in a DM. Admins can also pick people
who get a DM for every new request.

One bot can serve many Discord servers. Each one keeps its own settings (request channel, Valo server
address and bot secret), so nobody needs access to anyone else's media server. The bot keeps no requests
of its own: they all live on the Valo servers, so they survive the bot being offline.

- [1. Invite the bot to a Discord server](#1-invite-the-bot-to-a-discord-server)
- [2. Set it up (server admins)](#2-set-it-up-server-admins)
- [3. What your Valo server needs](#3-what-your-valo-server-needs)
- [4. Commands](#4-commands)
- [5. How it works](#5-how-it-works)
- [6. Limits of shared use](#6-limits-of-shared-use)
- [7. Run your own bot instead](#7-run-your-own-bot-instead)
- [8. Make the bot invitable by others (bot owner)](#8-make-the-bot-invitable-by-others-bot-owner)
- [Troubleshooting](#troubleshooting)

---

## 1. Invite the bot to a Discord server

You need the **Manage Server** permission on the Discord server you add it to.

Open this link, pick your server, and press **Authorize**:

```
https://discord.com/oauth2/authorize?client_id=1276156465446654074&permissions=19456&scope=bot+applications.commands
```

What it asks for:

| Permission                    | Why                                                        |
| ----------------------------- | ---------------------------------------------------------- |
| View Channels                 | see the request channel                                    |
| Send Messages                 | post request cards in the request channel                  |
| Embed Links                   | the request card (title, year, poster, requester)          |
| `applications.commands` scope | the `/film`, `/serie`, `/setup`, `/settings` and `/clear` commands |

It never needs Administrator and doesn't read messages. Its DMs need no permission in your server: Discord
lets a bot message the members of servers it shares with them, unless they have turned that off.

If the link says _"Private application cannot have a default authorization link"_ or _"integration
requires code grant"_, the bot owner hasn't made the bot public yet (see [section 8](#8-make-the-bot-invitable-by-others-bot-owner)).

## 2. Set it up (server admins)

When the bot joins, it posts a short welcome in the server's system channel. Members can't request
anything until an admin finishes setup. Every step answers only to you; nobody else sees it.

1. Run **`/setup`**. It shows a checklist with what's still missing.
2. **Pick the request channel**: `/settings channel #requests`.
   The bot checks that it can view the channel, send messages and embed links there, and says which
   permission is missing if not. Make the channel visible only to your staff if members shouldn't see
   each other's requests.
3. **Connect your Valo server**: `/settings server`. A private pop-up asks for:
   - **Server address**: where your Valo server is reachable on the internet, for example
     `https://media.example.com`. A trailing `/api` is fine, and `https://` is added if you leave it out.
   - **Bot secret**: the `BOT_API_SECRET` value from your Valo server's `.env`
     (see [section 3](#3-what-your-valo-server-needs)).

   The bot tests the connection first. It checks that `/api/info` answers with JSON and that
   `/api/requests` accepts the secret. If either fails, nothing is saved, and the message says why.
4. Optional: `/settings test` tests the connection again, and `/settings view` shows the settings
   (the secret masked, for example `a1b…9f0`) and when the bot last reached your server.

When all three lines in `/setup` are ticked, members can use `/film` and `/serie`. The pop-up keeps the
secret out of chat. Only people with **Manage Server** can change the settings.

To have the bot message admins about new requests, open the Valo app's **Admin › Requests** and tick
people under _Message on new requests_. It lists everyone in the Discord server, with a search bar. When
several Discord servers point at the same Valo server, each gets its own tab and its own picks. This needs the
bot owner to turn on the Server Members Intent ([section 8](#8-make-the-bot-invitable-by-others-bot-owner));
until then, the panel says so.

## 3. What your Valo server needs

- A running Valo server with the request API ([Requests and the Discord bot](admin-requests.md#1-the-server-endpoints)),
  reachable from the internet over HTTPS. The shared bot refuses private addresses such as `192.168.x.x`,
  `10.x.x.x`, `100.64.x.x` (Tailscale) or `localhost`. A server on your home network needs
  [your own bot](#7-run-your-own-bot-instead).
- A bot secret: add a long random value to the server's `.env` (or its settings) and restart it:

  ```
  BOT_API_SECRET=put-a-long-random-string-here      # e.g. output of: openssl rand -hex 32
  ```

  The bundled reference server takes it as `--bot-token` or `VALO_BOT_TOKEN`.

- No TMDB key on your side: the bot uses its own for the title picker.

These are the routes the bot calls, all with `Authorization: Bearer <BOT_API_SECRET>` except `/api/info`.
Compare the secret in constant time (`hash_equals`, `hmac.compare_digest`):

| Route                                    | When the bot calls it |
| ---------------------------------------- | --------------------- |
| `GET /api/info`                          | testing the connection. Any JSON object will do |
| `POST /api/requests`                     | someone requests a title. Body: `title, kind (movie\|series), year, imdb_id, tmdb_id, poster, requested_by, requester_id, message_id`, and `status: "available"` for a title the owner's server already has on disk. Answer `201` with the new request, or `200` with the open one when the title is already requested (the bot then deletes its new card and says "already requested") |
| `GET /api/requests?updated_after=<unix>` | every 30 seconds: requests changed since then, each with `id, status, notified, message_id, requester_id, requested_by, source, title, year, kind, poster, note, created, updated` |
| `GET /api/requests/{id}`                 | every 30 seconds, for each card still in the channel: a `404` means the request was removed, and the bot deletes its card |
| `PATCH /api/requests/{id}`               | after answering a requester: `{"notified": true\|false, "message_id": null}`; after posting a new card for a reopened request: `{"message_id": "…", "notified": null}`. Don't change `updated` for these |
| `DELETE /api/requests/{id}`              | `/clear` |
| `POST /api/log`                          | optional: `{level, message}` lines for the Valo admin log (cards deleted, DMs that failed) |
| `GET /api/requests/notify?guild=<id>`    | optional: when there's a new pending request. Answer `{"users": ["<discord id>", …]}`, the people the admin picked in that Discord server |
| `PUT /api/requests/notify/members`       | optional: every 10 minutes. Body `{"guild": {id, name}, "channel": {id, name}, "members": [{id, name, username, avatar}]}`, or `{"guild": {…}, "error": "…"}` when Discord won't list members. Keep each Discord server apart. Keep it for the app's Admin › Requests panel |
| `DELETE /api/requests/notify/members?guild=<id>` | optional: when the bot leaves that Discord server, or its `/settings` are reset or moved to another Valo server. Drop that server's list |

Statuses are `pending | approved | available | denied`. When an admin sets a final status (`available`
or `denied`), set `notified = null` so the bot picks it up on its next poll. A server without the two
optional `notify` routes answers `404`, and the bot just doesn't send new-request DMs there.

## 4. Commands

| Command             | Who           | What it does                                                   |
| ------------------- | ------------- | -------------------------------------------------------------- |
| `/film title:`      | everyone      | Request a movie: pick the right match from TMDB                |
| `/serie title:`     | everyone      | Request a series                                               |
| `/setup`            | Manage Server | Setup guide and checklist                                      |
| `/settings view`    | Manage Server | Channel, server address, masked secret, connection state       |
| `/settings channel` | Manage Server | Choose the request channel                                     |
| `/settings server`  | Manage Server | Enter the Valo server address and bot secret (private pop-up)  |
| `/settings test`    | Manage Server | Test the connection now                                        |
| `/settings reset`   | Manage Server | Forget this server's settings (not on the bot owner's own server) |
| `/clear`            | Manage Server | Remove all open requests and their cards                       |

Every answer is visible only to whoever ran the command. The commands don't work in DMs.

## 5. How it works

**A request.** `/film Dune` shows up to 10 TMDB matches in a menu, plus _None of these_. The member
has a minute to pick one. The bot posts a card in the request channel (title, year, poster, who asked), then
sends the request to the Valo server with the card's message id. If the title is already open there, the
card is deleted again and the member is told it's already requested.

**Answers.** Every 30 seconds the bot asks each connected Valo server what changed:

```
admin approves / denies / marks available in the Valo app
bot: GET /api/requests?updated_after=…   (every 30 s)
   ├─ available ► deletes the card, DMs the requester "Added – Watch now ↗"
   ├─ denied    ► deletes the card, DMs the requester the admin's note
   └─ then PATCH notified = true, or false when the DM failed (DMs closed)
```

- The _Watch now_ link points at the Valo server's address. For the bot owner's own server it uses `APP_URL`.
- If a card can't be deleted, the DM waits and the bot tries again on the next two polls. After the third
  try it gives up, writes an error to the Valo admin log and sends the DM anyway.
- A Discord request moved back to _pending_ or _approved_ after it was answered gets a fresh card
  ("reopened"), so it can be answered again.
- A request removed in the Valo app loses its card within a poll or two. The bot checks up to 25 of its
  cards per poll, and a `404` means the request is gone.

**New-request DMs.** When a poll turns up a new pending request (from Discord or the Valo app), the bot
reads who the admin picked for that Discord server (`GET /api/requests/notify?guild=<id>`). Each of them gets a DM with the title, year,
poster, who asked and where, and a link to Valo. Each request is announced once. Requests made before the
bot started announcing for that server never are, so turning the feature on doesn't send the backlog. A DM
that fails is written to the admin log.

To offer the list of people, the bot sends the Valo server everyone (not bots) in the Discord server, every
10 minutes and right after `/settings channel`. It says which Discord server the list is for, so several
Discord servers can share one Valo server: each keeps its own list and picks, and gets its own tab in the app.
When the bot leaves a Discord server, or its settings there are reset or moved to another Valo server, the
bot tells the old Valo server, which drops that tab at once.
Discord only gives a bot a server's member list when the Server Members Intent is on. When it's off, the bot
sends that reason instead, and the app shows it on that server's tab.

**The bot owner's own server** (the one in `GUILD_ID`, whose media folders the bot can see) gets more:

- Before posting a card, the bot checks the movie or series folder. A title that's already on disk is
  renamed into place, recorded as `available` straight away, and the member gets the _Added_ DM at once.
  Titles it has added before are answered with "already in the library".
- When a request there is marked available, the bot renames the new files (`rename-movies.js`,
  `rename-series.js`) before telling the requester.
- Deleting a request in the Valo app removes its card at once: the server calls the bot's
  `POST /discord/delete-message` (port 4000, bot secret), not just the next poll.
- Its settings come from the bot's `.env` the first time, and `/settings reset` won't clear them.

## 6. Limits of shared use

- **Your server must be public.** The shared bot can't reach a media server that's only on your home
  network. Put it behind HTTPS (a reverse proxy, a tunnel) or run [your own bot](#7-run-your-own-bot-instead)
  on the same network.
- **No file checks.** The "already on disk" shortcut and file renaming only work for the bot owner's
  own server, which has its media folders mounted. Other servers always get a normal request.
- **Cards go away within a poll.** On other servers, a request removed in the Valo app keeps its card for up
  to a minute or so; `/clear` removes them all at once.
- **The bot owner can see** which Discord servers use the bot and the stored settings, secrets included,
  in the bot's database. Only add the bot if you trust whoever runs it, or run your own.
- **DMs can fail.** Members with DMs from server members turned off still get their request answered. The
  Valo server records `notified: false`, and the app warns the admin.

## 7. Run your own bot instead

If you'd rather not depend on someone else's bot, or your media server is on a private network, run your own
copy with your own bot account. The code is in the `valo-discord-bot` repository. For a smaller, single-file
alternative in Python, see [the bot in the requests guide](admin-requests.md#3-run-the-bot).

### Create the Discord application

1. <https://discord.com/developers/applications> → **New Application** → name it (for example "Valo").
2. **Bot** → **Reset Token** → copy the token. Keep it secret.
3. Still under **Bot**, turn on **Server Members Intent** if you want new-request DMs (see section 8).
4. Note the **Application ID** (General Information → _Application ID_). This is `CLIENT_ID`.
5. Invite it with the link from section 1, replacing `client_id=` with your Application ID.

### Configure it

Requirements: Node.js 20+ or Docker. It's an ES-module Node app (`server.js`, with `guilds.js` and `db.js`
for the SQLite database in `data/data.db`, `tmdb.js`, `register-commands.js` and the `rename-*.js` scripts).

`.env`:

```
DISCORD_TOKEN=your-bot-token
CLIENT_ID=your-application-id
TMDB_API_KEY=your-tmdb-api-key        # free at themoviedb.org; without it /film skips the picker and uses the typed title

# Optional: your own Discord server and Valo server, set up from here on first start
# (afterwards the bot's database wins; change them with /settings). This server
# also gets the file checks and renames from section 5.
GUILD_ID=your-discord-server-id
REQUEST_CHANNEL_ID=your-request-channel-id
LARAVEL_URL=http://172.18.0.1           # your Valo server; private addresses are fine for this one
BOT_API_SECRET=same-value-as-on-your-valo-server
APP_URL=https://media.example.com       # used for the "Watch now" link
MOVIES_DIR=/media/movies                # where it looks for files on disk
SERIES_DIR=/media/series
```

### Start it

```sh
npm install
node register-commands.js     # registers the slash commands (once, and after command changes)
node server.js
```

or with Docker: `docker compose up -d --build`, then `docker exec media-bot node register-commands.js`.
The compose file mounts `./data` (the settings of every Discord server; back it up) and the media folders,
and publishes the bot's small HTTP API (port 4000) on the Docker bridge only (`172.18.0.1:4000`), where
your own Valo server reaches it. That API only takes your own server's bot secret.

Then run `/setup` in your Discord server, unless the optional `.env` lines already set it up.

## 8. Make the bot invitable by others (bot owner)

1. Go to <https://discord.com/developers/applications> and open the application.
2. **Installation** (or **OAuth2**): set _Install Link_ to **Discord Provided Link** or **None**, and enable
   the scopes `bot` + `applications.commands` with the permissions above.
3. **Bot** → turn **Public Bot** on. Leave **Requires OAuth2 Code Grant** off.
4. **Privileged Gateway Intents**: turn on **Server Members Intent** for new-request DMs. Without it,
   everything else works, but the Valo app can't list who to message. Leave _Presence_ and
   _Message Content_ off: the bot never reads messages. The bot doesn't ask for the intent when it logs in
   (it fetches members over Discord's REST API), so it keeps running whether the intent is on or off.
5. The commands are global. After changing the command list, run once:

   ```sh
   docker exec media-bot node register-commands.js
   ```

   New global commands can take a few minutes to appear everywhere.

Discord asks for verification once the bot is in 100 or more servers. From then on, a privileged intent
such as Server Members has to be approved by Discord as part of that.

## Troubleshooting

| Symptom                                         | Fix |
| ----------------------------------------------- | --- |
| Slash commands don't show up                    | Wait a few minutes after `register-commands.js`; re-invite the bot with the `applications.commands` scope |
| "Valo is not set up on this server yet"         | An admin must run `/setup` and finish the three steps |
| `/settings server`: "private network"           | The address must be public HTTPS, not `localhost` or `192.168.x.x`; or run your own bot |
| `/settings server`: "rejected the bot secret"   | `BOT_API_SECRET` on the server and the secret you typed differ; restart the server after changing `.env` |
| `/settings server`: "no bot request API"        | The server is too old or lacks the request routes |
| "I can no longer see the request channel"       | Give the bot View Channel, Send Messages and Embed Links on that channel, then `/settings channel` again |
| Member didn't get a DM                          | They have DMs from server members closed; the request is still updated (`notified: false`) |
| Request cards not deleted                       | Check the bot can still see the channel; failures are in the Valo admin log |
| Admin › Requests: "hasn't sent who is in its Discord server yet" | The bot is older than this feature, or hasn't polled yet: it sends the list within 10 minutes of starting |
| Admin › Requests: "Turn on Server Members Intent" | Section 8, step 4. The list arrives within 10 minutes, or right after `/settings channel` |
| Nobody gets new-request DMs                     | Tick people in Admin › Requests. Only requests made after the bot started announcing are sent |
