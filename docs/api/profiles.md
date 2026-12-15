# Profiles ("Who's watching?")

An account can have up to five profiles, like on a streaming service: one account (say `Johansen`) signs in once, then each person picks their profile. Each profile has its own watch progress, My list and Continue watching, and can have:

- an **age limit**, which makes it a **kids profile**: it only sees titles rated for that age or younger, as a [kids account](admin.md#kids-accounts) does;
- a 4-digit **PIN**, asked when switching into it, so a kid can't open an adult profile.

The app shows _Who's watching?_ after signing in and every time it starts, and _Switch profile_ in the profile menu goes back to it. Switching isn't signing out: the token stays valid and moves to the other profile. _Sign out_ ends the session as before.

All of this is optional. Without `GET /api/profiles` (`404`, `405` or `501`), the app skips the screen and everyone watches as the account.

## How it works on the server

Each token is on one profile at a time. A new token (after [`POST /api/login`](auth.md)) is on the account's own profile, `main`, whose progress and lists are the account's from before profiles, so nothing watched earlier is lost. Every per-user endpoint answers for the token's profile:

- [`/api/progress`](progress.md), [`/api/mylist` and `/api/hidden`](lists.md): that profile's own.
- [`/api/library`](library.md), streams, `/api/addons` and `/api/watchers`: filtered for a kids profile exactly as for a kids account.
- [`/api/me`](auth.md#get-apime-optional) and `/api/login` add `"profile"` (in the shape below) and report `kid`/`max_age` for the profile. `admin` is `false` on a kids profile, and `/api/admin/…` and `POST /api/password` answer `403` there.

An admin-made kids account caps every profile on it: a profile's age limit can't go above the account's.

## `GET /api/profiles`

```json
{
  "profiles": [
    { "id": "main", "name": "Johansen", "main": true, "kid": false, "max_age": null, "locked": true },
    { "id": "3f9a1c2e", "name": "Emma", "main": false, "kid": true, "max_age": 7, "locked": false }
  ],
  "current": "main",
  "max": 5,
  "can_manage": true
}
```

| Field        | Type   |                                                                                     |
| ------------ | ------ | ----------------------------------------------------------------------------------- |
| `profiles`   | array  | The account's own profile first                                                     |
| `id`         | string | Used in the URLs below                                                              |
| `name`       | string | Shown on the tile; the account's own defaults to its display name                   |
| `main`       | bool   | The account's own profile: it can't be deleted                                      |
| `kid`, `max_age` | bool, int or null | A kids profile and its age limit                                     |
| `locked`     | bool   | Has a PIN. The PIN itself is never sent                                             |
| `current`    | string | The profile this token is on                                                        |
| `max`        | int    | How many profiles an account can have                                               |
| `can_manage` | bool   | `false` on a kids profile: it can pick a profile, but not add, change or delete one |

## `POST /api/profiles/<id>/select`

Puts this token on profile `<id>`. Body `{}`, or `{"pin": "1234"}` for a locked profile. Answers `200` with the same body as [`GET /api/me`](auth.md#get-apime-optional). A missing or wrong PIN gets `403` with `{"error": "wrong PIN", "pin_required": true}`; the bundled server waits a second before answering, to slow down guessing. Selecting the profile the token is already on needs no PIN.

## `POST /api/profiles`

Adds a profile: `{"name": "Emma", "max_age": 7, "pin": "1234"}` (`max_age` and `pin` optional). `201` with the new profile. `422` with a message when the account already has `max` profiles, the name is empty or the PIN isn't 4 digits. `403` from a kids profile.

## `PATCH /api/profiles/<id>`

Any of `name`, `max_age` (`null`: no age limit) and `pin` (`null` or `""`: no PIN). `200` with the profile. `422` when the change would leave no profile without an age limit (someone has to be able to manage the profiles), and `403` from a kids profile.

## `DELETE /api/profiles/<id>`

Deletes a profile with its progress and lists, and signs out the devices that were on it. `422` for the account's own profile or the one this token is on; `403` from a kids profile.
