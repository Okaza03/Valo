import { ArrowDownToLineIcon, ArrowRightIcon, TvIcon } from "lucide-react"
import { useReducedMotion } from "motion/react"
import { GitHubIcon, PlatformIcon } from "@/components/brand-icons"
import { Poster } from "@/components/poster"
import { BlurFade } from "@/components/ui/blur-fade"
import { Button } from "@/components/ui/button"
import { allFiles, useDetected, type PlatformId, type ReleaseInfo } from "@/downloads"
import { GITHUB, RELEASES } from "@/release"

// Seven columns of posters on a tilted plane, drifting in turns up and down.
function PosterWall() {
  return (
    <div className="pointer-events-none absolute inset-0 -z-10 overflow-hidden" aria-hidden="true">
      <div className="absolute inset-x-[-20%] top-[-30%] h-[160%] [perspective:1200px]">
        <div className="grid h-full grid-cols-5 gap-4 opacity-[0.55] [transform:rotateX(38deg)_rotateZ(-10deg)] sm:grid-cols-7">
          {Array.from({ length: 7 }, (_, col) => (
            <div
              key={col}
              className={col % 2 ? "animate-drift-down" : "animate-drift-up"}
              style={{ ["--drift" as string]: `${70 + col * 9}s` }}
            >
              {/* twice over, so the -50% loop is seamless */}
              {[0, 1].map((half) => (
                <div key={half} className="flex flex-col gap-4 pb-4">
                  {Array.from({ length: 6 }, (_, k) => (
                    <Poster key={k} i={col * 3 + k} />
                  ))}
                </div>
              ))}
            </div>
          ))}
        </div>
      </div>
      {/* fade the wall into the page so the text stays readable */}
      <div className="absolute inset-0 bg-[radial-gradient(ellipse_60%_55%_at_50%_38%,var(--background)_25%,transparent_80%)] opacity-90" />
      <div className="absolute inset-0 bg-gradient-to-b from-background/70 via-background/40 to-background" />
      <div className="absolute top-[18%] left-1/2 size-[640px] -translate-x-1/2 rounded-full bg-[#4a7cf7]/15 blur-[140px]" />
    </div>
  )
}

// One button a platform, each straight to its file (the Samsung TV app installs
// through TizenBrew, so that one goes to the instructions).
const quick: { label: string; note?: string; file?: string; href?: string; icon: PlatformId | "tv" }[] = [
  { label: "Windows", file: "win-x64", icon: "windows" },
  { label: "Linux", note: "AppImage", file: "appimage", icon: "linux" },
  { label: "macOS", note: "experimental", file: "mac-arm", icon: "macos" },
  { label: "Android TV", file: "tv", icon: "android" },
  { label: "Android", file: "phone", icon: "android" },
  { label: "Samsung TV", note: "TizenBrew", href: `${GITHUB}/tree/main/apps/tizen#installing`, icon: "tv" },
]

function QuickDownloads({ rel }: { rel: ReleaseInfo }) {
  return (
    <div className="mt-8 flex flex-wrap items-center justify-center gap-2">
      {quick.map((q) => {
        const f = q.file ? allFiles.find((x) => x.id === q.file) : undefined
        const href = f ? rel.href(f) : q.href!
        return (
          <a
            key={q.label}
            href={href}
            className="inline-flex items-center gap-2 rounded-full border border-white/10 bg-black/40 px-3.5 py-1.5 text-sm text-foreground/85 backdrop-blur-md transition-colors hover:border-white/25 hover:text-foreground"
          >
            {q.icon === "tv" ? <TvIcon className="size-4 opacity-80" /> : <PlatformIcon id={q.icon} className="size-4 opacity-80" />}
            {q.label}
            {q.note && <span className="text-xs text-muted-foreground">{q.note}</span>}
          </a>
        )
      })}
      <a href="#download" className="px-2 text-sm text-muted-foreground underline-offset-4 hover:text-foreground hover:underline">
        All files
      </a>
    </div>
  )
}

// The real app: a 20-second clip of the home page, browsing and playback.
function Clip() {
  const reduce = useReducedMotion()
  return (
    <div className="overflow-hidden rounded-2xl border border-white/10 bg-black shadow-[0_40px_120px_-30px_rgba(74,124,247,.45)]">
      <video
        className="block aspect-video w-full"
        src="./demo.mp4"
        poster="./demo-poster.jpg"
        autoPlay={!reduce}
        controls={!!reduce}
        muted
        loop
        playsInline
        preload="metadata"
        aria-label="Valo in use: the home page, browsing and search, a details page, and playback"
      />
    </div>
  )
}

export function Hero({ rel }: { rel: ReleaseInfo }) {
  const detected = useDetected()
  const file = detected?.kind === "file" ? allFiles.find((f) => f.id === detected.fileId) : undefined

  return (
    <section id="top" className="grain relative isolate overflow-hidden pt-28 sm:pt-32">
      <PosterWall />

      <div className="mx-auto flex max-w-4xl flex-col items-center px-4 text-center sm:px-6">
        <BlurFade delay={0.05}>
          <a
            href={rel.tag ? `${RELEASES}/tag/${rel.tag}` : `${RELEASES}/latest`}
            className="group mb-6 inline-flex items-center gap-2.5 rounded-full border border-white/10 bg-black/40 py-1 pr-3 pl-1 text-sm text-muted-foreground backdrop-blur-md transition-colors hover:border-white/20 hover:text-foreground"
          >
            <span className="rounded-full bg-primary/20 px-2 py-0.5 font-mono text-[11px] font-medium text-primary">
              {rel.version ? `v${rel.version}` : "new"}
            </span>
            {rel.version ? "Read what's new" : "Free and open source"}
            <ArrowRightIcon className="size-3.5 transition-transform group-hover:translate-x-0.5" />
          </a>
        </BlurFade>

        <BlurFade delay={0.12}>
          <h1 className="font-display text-[2.6rem] leading-[0.98] tracking-[-0.01em] sm:text-7xl md:text-[5.2rem]">
            <span className="block">A fast, native player</span>
            <span className="block bg-gradient-to-r from-[#8fb0ff] via-[#c7b5ff] to-[#ffc4a3] bg-clip-text pr-[0.06em] pb-[0.08em] italic text-transparent">
              for your media library.
            </span>
          </h1>
        </BlurFade>

        <BlurFade delay={0.2}>
          <p className="mt-7 max-w-2xl text-lg text-pretty text-muted-foreground sm:text-xl">
            Point it at a folder on nginx or Caddy and start watching. No media server required.
          </p>
        </BlurFade>

        <BlurFade delay={0.28}>
          <div className="mt-10 flex flex-wrap items-center justify-center gap-3">
            <Button asChild size="lg" className="group relative h-12 overflow-hidden rounded-full px-7 text-base shadow-[0_0_50px_-10px_rgba(74,124,247,.9)]">
              <a href={file ? rel.href(file) : "#download"}>
                <span className="absolute inset-0 -translate-x-full bg-gradient-to-r from-transparent via-white/25 to-transparent transition-transform duration-700 group-hover:translate-x-full" />
                <ArrowDownToLineIcon data-icon="inline-start" className="size-5" />
                {detected && detected.kind !== "unsupported" ? `Download for ${detected.label}` : "Download Valo"}
              </a>
            </Button>
            <Button asChild size="lg" variant="outline" className="h-12 rounded-full border-white/15 bg-black/30 px-7 text-base backdrop-blur-md">
              <a href={GITHUB}>
                <GitHubIcon data-icon="inline-start" className="size-5" />
                Star on GitHub
              </a>
            </Button>
          </div>
          <p className="mt-4 font-mono text-xs tracking-wide text-muted-foreground/80 uppercase">
            {detected?.kind === "unsupported" ? `No ${detected.label} build yet · ` : ""}
            Free · Open source · Your own server
          </p>
          <QuickDownloads rel={rel} />
        </BlurFade>
      </div>

      <div className="relative z-20 mx-auto mt-12 max-w-6xl px-3 sm:mt-14 sm:px-6">
        <BlurFade delay={0.34}>
          <Clip />
        </BlurFade>
      </div>
      <div className="h-20 sm:h-28" />
    </section>
  )
}
