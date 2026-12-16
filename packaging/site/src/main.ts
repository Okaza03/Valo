import "./style.css"

// Fills the download cards from the release's files, and points the big
// download button at the best one for this visitor. Without JavaScript, or
// when GitHub doesn't answer, every card links to the release page.

const REPO = "Okaza03/Valo"
const RELEASES = `https://github.com/${REPO}/releases`

type Os = "linux" | "windows" | "android" | "androidtv" | "mac"
const NAMES: Record<Os, string> = { linux: "Linux", windows: "Windows", android: "Android", androidtv: "Android TV", mac: "macOS" }

// publish-repo.sh fills in the JSON in index.html; a local preview (placeholders
// left as they are) uses the latest release
type Pinned = { base: string; tag: string }
function pinned(): Pinned | null {
  try {
    const raw = JSON.parse(document.getElementById("valo-release")?.textContent ?? "") as Pinned
    return raw.tag.includes("@") ? null : raw
  } catch {
    return null
  }
}
const pin = pinned()
const base = pin?.base ?? "https://okaza03.github.io/Valo"

const cmd = document.getElementById("flatpak-cmd")
if (cmd) cmd.textContent = `flatpak install --user ${base}/valo.flatpakref`

// the clip plays by itself, unless the visitor asked for less motion
const demo = document.getElementById("demo") as HTMLVideoElement | null
if (demo && matchMedia("(prefers-reduced-motion: reduce)").matches) {
  demo.autoplay = false
  demo.pause()
  demo.controls = true
}

// ---- the visitor's platform

const ua = navigator.userAgent.toLowerCase()
const os: Os | null = /android/.test(ua)
  ? /\b(tv|aft|bravia|shield|googletv)\b/.test(ua) ? "androidtv" : "android"
  : /windows/.test(ua) ? "windows"
  : /mac os|macintosh/.test(ua) ? "mac"
  : /linux|x11|cros/.test(ua) ? "linux"
  : null

const hero = document.getElementById("hero-dl") as HTMLAnchorElement | null
if (os) {
  const card = document.querySelector(`.dl-card[data-os="${os}"]`)
  if (card) {
    card.classList.add("yours")
    const tag = card.querySelector(".tag")
    if (tag && os !== "mac") {
      tag.textContent = "Your device"
      tag.classList.add("you")
    }
    const label = hero?.querySelector("span")
    if (label) label.textContent = `Download for ${NAMES[os]}`
  }
}

// ---- which platform a release file belongs to, from its name

type Kind = { os: Os; label: string; rank: number; noArch?: boolean }

function arch(n: string) {
  if (/aarch64|arm64/.test(n)) return "ARM64"
  if (/x86_64|amd64|x64/.test(n)) return "x64"
  return ""
}

function classify(name: string): Kind | null {
  const n = name.toLowerCase()
  if (/\.(sha\d*|sig|asc|txt|json|blockmap|sym|pdb)$/.test(n)) return null
  if (n.endsWith(".apk")) return { os: /tv/.test(n) ? "androidtv" : "android", label: "APK", rank: 0 }
  if (n.endsWith(".dmg")) {
    const m = /aarch64|arm64/.test(n) ? "Apple silicon" : /x86_64|intel/.test(n) ? "Intel" : ""
    return { os: "mac", label: m ? `${m} (.dmg)` : "Disk image (.dmg)", rank: m === "Intel" ? 1 : 0, noArch: true }
  }
  if (/\.(exe|msi)$/.test(n)) return { os: "windows", label: `Installer (.${n.split(".").pop()})`, rank: 0 }
  if (n.endsWith(".zip") && /win/.test(n)) return { os: "windows", label: "Portable (.zip)", rank: 1 }
  if (n.endsWith(".appimage")) return { os: "linux", label: "AppImage", rank: 0 }
  if (n.endsWith(".flatpak")) return { os: "linux", label: "Flatpak bundle", rank: 1 }
  if (n.endsWith(".deb")) return { os: "linux", label: "Debian / Ubuntu (.deb)", rank: 2 }
  if (/\.tar\.(gz|xz|zst)$/.test(n) && /linux/.test(n)) return { os: "linux", label: `Portable (.tar.${n.split(".").pop()})`, rank: 3 }
  return null
}

function size(b: number) {
  return b >= 1048576 ? `${(b / 1048576).toFixed(1)} MB` : `${Math.max(1, Math.round(b / 1024))} KB`
}

// ---- the release

type Release = {
  tag_name: string
  html_url: string
  published_at: string
  assets: { name: string; size: number; browser_download_url: string }[]
}
type File = { url: string; name: string; size: number; label: string; rank: number }

async function load() {
  const url = pin
    ? `https://api.github.com/repos/${REPO}/releases/tags/${pin.tag}`
    : `https://api.github.com/repos/${REPO}/releases/latest`
  const res = await fetch(url, { headers: { Accept: "application/vnd.github+json" } })
  if (!res.ok) throw new Error(String(res.status))
  const rel = (await res.json()) as Release

  const groups: Partial<Record<Os, File[]>> = {}
  for (const asset of rel.assets) {
    const c = classify(asset.name)
    if (!c) continue
    const a = c.noArch ? "" : arch(asset.name.toLowerCase())
    ;(groups[c.os] ??= []).push({
      url: asset.browser_download_url,
      name: asset.name,
      size: asset.size,
      label: c.label + (a ? ` · ${a}` : ""),
      rank: c.rank * 2 + (a === "ARM64" ? 1 : 0),
    })
  }

  for (const box of document.querySelectorAll<HTMLElement>("[data-files]")) {
    const list = groups[box.dataset.files as Os]
    if (!list) continue // keeps the release-page link
    list.sort((x, y) => x.rank - y.rank)
    box.replaceChildren(
      ...list.map((f) => {
        const link = document.createElement("a")
        link.className = "file"
        link.href = f.url
        link.title = f.name
        const label = document.createElement("span")
        label.textContent = `↓ ${f.label}`
        const sz = document.createElement("small")
        sz.textContent = size(f.size)
        link.append(label, sz)
        return link
      }),
    )
  }

  const info = document.getElementById("release-info")
  if (info) {
    const date = new Date(rel.published_at).toLocaleDateString(undefined, { year: "numeric", month: "long", day: "numeric" })
    info.textContent = `Latest version ${rel.tag_name}, released ${date}. `
    const notes = document.createElement("a")
    notes.href = rel.html_url
    notes.textContent = "What's new →"
    info.append(notes)
  }

  // The big button downloads the best file for this device. Not on a Mac:
  // browsers there report Intel on Apple silicon too.
  const best = os && os !== "mac" ? groups[os]?.[0] : undefined
  if (hero && best) hero.href = best.url
}

load().catch(() => {
  // GitHub unreachable or rate-limited: the cards keep their release-page links
  if (pin) for (const a of document.querySelectorAll<HTMLAnchorElement>(`a[href="${RELEASES}/latest"]`)) a.href = `${RELEASES}/tag/${pin.tag}`
})
