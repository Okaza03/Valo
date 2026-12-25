# Upload

[← Back to the Admin API](admin.md)

The Admin page's _Upload_ section lets an admin put movies and episodes on the server from the desktop app. It shows the server's movie and series folders on every disk side by side, each with its free space. The admin picks one, goes into the folder they want (or makes one, e.g. `Heat.1995`, or `Dark` then `Season 01`), and chooses files to upload there.

Files go in chunks, one file at a time, on a thread of their own, so the admin can look at other pages meanwhile; the sidebar counts the uploads still going. Each file shows how far it got, its speed and the time left, and can be stopped. A dropped connection is retried. Uploading starts no sync: the new titles show up once the admin runs one from the dashboard ([`POST /api/admin/rescan`](admin.md#post-apiadminrescan) or a sync).

If Valo closes mid-upload, what arrived stays on the server. Picking the same file (same name and size) into the same folder again carries on from there. The section lists the server's unfinished uploads with a _Delete_ button for ones nobody will finish.

Each file and folder has a _⋮_ menu with _Rename_ and _Delete…_, on a server that says it can (`manage`, below). Deleting asks first, and is for good.

## The folders

Every movie and series folder the server is set up with is a _root_ (on the Valo Laravel server: `MOVIES_DIR` and `MOVIES_DIRS`, `SERIES_DIR` and `SERIES_DIRS`). The app only browses and uploads inside them, by a path relative to the root. The server must refuse any path that leaves its root: `..`, hidden names, and symlinks pointing elsewhere.

### `GET /api/admin/upload/folders[?root=<id>&path=<folder>]`

Without `root`, just the roots. With it, also what's in the folder `path` of that root (`""` or none: the root itself). Folders and files whose names start with `.` aren't listed.

```json
{
  "roots": [
    { "id": "movies-1", "kind": "movies", "disk": "Disk 1", "path": "/mnt/disk1/media/movies",
      "free_bytes": 812000000000, "total_bytes": 4000000000000, "writable": true },
    { "id": "series-1", "kind": "series", "disk": "Disk 1", "path": "/mnt/disk1/media/series", "…": "…" },
    { "id": "movies-0", "kind": "movies", "disk": "Disk 2", "path": "/media/movies", "…": "…" },
    { "id": "series-0", "kind": "series", "disk": "Disk 2", "path": "/media/series", "…": "…" }
  ],
  "chunk_size": 16777216,
  "manage": true,
  "root": "series-0",
  "path": "Dark",
  "folders": [{ "name": "Season 01" }, { "name": "Season 02" }],
  "files": [{ "name": "poster.jpg", "size": 482113 }]
}
```

| Field        |                                                                                         |
| ------------ | --------------------------------------------------------------------------------------- |
| `id`         | what the other calls name the root by                                                   |
| `kind`       | `movies` or `series`                                                                    |
| `disk`       | the disk it's on, for its label ("Disk 1 · Movies"); `null` when the server can't tell  |
| `free_bytes`, `total_bytes` | the disk's free and total space                                          |
| `writable`   | the server can write there; the app doesn't offer to upload when it can't               |
| `chunk_size` | the largest chunk the server takes in one request, in bytes                             |
| `manage`     | the server can [rename and delete](#renaming-and-deleting); without it the app doesn't offer to |

`404` when the root or folder isn't there, `422` when the path isn't allowed.

### `POST /api/admin/upload/folders`

```json
{ "root": "series-1", "path": "", "name": "Severance" }
```

Makes the folder `name` in `path`. `201` with `{ "root": "series-1", "path": "Severance" }`; `409` when it's already there, `422` for a name with a slash or a leading dot.

## Renaming and deleting

Both take the `path` of a file or folder inside the root, and follow the same rules as browsing: nothing outside the root, no hidden names, and never the root itself. A symlink is renamed or deleted itself; the server must not follow it and delete what it points to.

Answer `409` while an upload is going into the folder, and `404` with a message when the file or folder isn't there any more.

### `PATCH /api/admin/upload/item`

```json
{ "root": "movies-0", "path": "Heat.1995/Heat.1995.1080p.mkv", "name": "Heat.1995.2160p.mkv" }
```

`200` with the new path, and optionally a `note` the app shows after "Renamed … to …":

```json
{ "root": "movies-0", "path": "Heat.1995/Heat.1995.2160p.mkv", "note": null }
```

`409` when the new name is taken, `422` for a name that isn't allowed. The app keeps a file's ending; a server should refuse to change it to something that can't be uploaded.

The title should keep its details and everyone's watch progress. The Laravel server points the library at the new name right away. It names a movie's or episode's own folder after its video, so renaming one renames the other: `path` then has the new folder too, and the app goes there. When it can't tell what a file is any more (a season folder renamed, or an episode given another number), `note` asks for a sync.

### `DELETE /api/admin/upload/item?root=<id>&path=<file or folder>`

Deletes it from the disk, a folder with everything in it. `204`. The titles whose files are gone leave the library, with their watch progress. `500` with a message when some of it couldn't be deleted.

## Uploading a file

1. `POST /api/admin/uploads` with where it goes, its name and size. The answer says how much already arrived (`offset`) and how big a chunk can be.
2. `PUT /api/admin/uploads/{id}?offset=N` with the next chunk as the body, until `offset` reaches `size`.
3. `POST /api/admin/uploads/{id}/finish` moves the whole file into place.

### `POST /api/admin/uploads`

```json
{ "root": "series-0", "path": "Dark/Season 01", "filename": "Dark.S01E01.1080p.mkv", "size": 2147483648 }
```

```json
{
  "id": "Xk2pQ9…", "root": "series-0", "path": "Dark/Season 01",
  "filename": "Dark.S01E01.1080p.mkv", "size": 2147483648,
  "offset": 0, "chunk_size": 16777216,
  "by": "boss", "started_at": "2026-11-21T10:00:00+00:00"
}
```

`201` for a new upload. When an unfinished upload is going to the same place with the same name and size, the server answers `200` with that one instead, so the app carries on from its `offset`.

| Status | When                                                               |
| ------ | ------------------------------------------------------------------ |
| `409`  | a file with that name is already in the folder                     |
| `422`  | not a video (mp4, mkv, avi, mov), subtitle (srt, vtt) or image (jpg, png), or no `size` |
| `507`  | the disk hasn't room for it                                        |

The Laravel server writes the chunks to a hidden `.<filename>.part` next to where the file goes, so finishing is a rename on the same disk, never a copy.

### `PUT /api/admin/uploads/{id}?offset=N`

The bytes from `N` on, as the body (`Content-Type: application/octet-stream`), at most `chunk_size` of them. `200` with `{ "offset": 33554432, "size": 2147483648 }`.

`409` with `{ "offset": … }` when `N` isn't where the upload is: a chunk sent twice after a dropped answer, or one lost. The app sends from that offset instead. `422` when the body goes past `size`.

### `GET /api/admin/uploads`, `GET /api/admin/uploads/{id}`

The unfinished uploads, oldest first, or one of them, shaped as above.

### `POST /api/admin/uploads/{id}/finish`

`200` with `{ "root": "series-0", "path": "Dark/Season 01/Dark.S01E01.1080p.mkv", "size": 2147483648 }`. `409` with `offset` when not all of it arrived, or when a file with that name appeared in the folder meanwhile.

### `DELETE /api/admin/uploads/{id}`

Stops it and deletes what arrived. `204`.

## Chunk size and proxies

Laravel refuses a request body bigger than PHP's `post_max_size`, PUT or not, and nginx one bigger than `client_max_body_size` (1 MB unless set). The Valo server's Docker images set `post_max_size` to 64 MB (`docker/php/uploads.ini`) and send chunks of `MEDIA_UPLOAD_CHUNK_MB` (16 by default), always below `post_max_size`. Any nginx or other proxy in front of it must allow a chunk too:

```nginx
client_max_body_size 64m;
```

When a proxy refuses a chunk (`413`), the app says so and names both settings.
