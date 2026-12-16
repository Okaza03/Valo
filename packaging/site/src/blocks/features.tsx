import { CheckIcon, LoaderCircleIcon, SearchIcon } from "lucide-react"
import { AnimatePresence, motion, useInView, useReducedMotion } from "motion/react"
import { useEffect, useRef, useState, type ReactNode } from "react"
import { PlatformIcon } from "@/components/brand-icons"
import { Poster } from "@/components/poster"
import { SectionHeading } from "@/components/section-heading"
import { BlurFade } from "@/components/ui/blur-fade"
import { Marquee } from "@/components/ui/marquee"
import { platforms } from "@/downloads"
import { cn } from "@/lib/utils"

/** Steps 0..n-1 every `ms` while on screen. */
function useTicker(n: number, ms: number) {
  const ref = useRef<HTMLDivElement>(null)
  const seen = useInView(ref, { amount: 0.4 })
  const reduce = useReducedMotion()
  const [i, setI] = useState(0)
  useEffect(() => {
    if (!seen || reduce) return
    const t = setInterval(() => setI((x) => (x + 1) % n), ms)
    return () => clearInterval(t)
  }, [seen, reduce, n, ms])
  return [ref, i] as const
}

function Cell({ title, body, children, className, delay = 0 }: { title: string; body: string; children: ReactNode; className?: string; delay?: number }) {
  return (
    <BlurFade inView delay={delay} className={cn("h-full", className)}>
      <div className="group relative flex h-full flex-col overflow-hidden rounded-3xl border border-white/[0.07] bg-gradient-to-b from-white/[0.04] to-white/[0.01] transition-colors duration-500 hover:border-white/15">
        <div className="relative min-h-52 flex-1 overflow-hidden">{children}</div>
        <div className="relative p-6 pt-4 sm:p-7 sm:pt-4">
          <h3 className="mb-1.5 text-lg font-semibold tracking-tight">{title}</h3>
          <p className="text-[15px] leading-relaxed text-muted-foreground">{body}</p>
        </div>
      </div>
    </BlurFade>
  )
}

// ---- previews

const queries = ["Sci-fi", "Christopher", "Season 2", "Documentary"]

function LibraryPreview() {
  const [ref, i] = useTicker(queries.length, 2600)
  return (
    <div ref={ref} className="absolute inset-0 flex flex-col gap-4 pt-7">
      <div className="mx-7 flex h-10 items-center gap-2.5 rounded-xl border border-white/10 bg-black/40 px-3.5 text-sm">
        <SearchIcon className="size-4 text-muted-foreground" />
        <AnimatePresence mode="wait">
          <motion.span key={i} initial={{ opacity: 0, y: 6 }} animate={{ opacity: 1, y: 0 }} exit={{ opacity: 0, y: -6 }} transition={{ duration: 0.25 }}>
            {queries[i]}
          </motion.span>
        </AnimatePresence>
        <span className="h-4 w-px animate-pulse bg-primary" />
        <span className="ml-auto hidden font-mono text-[11px] text-muted-foreground sm:inline">titles · genres · directors</span>
      </div>
      <div className="[mask-image:linear-gradient(90deg,transparent,#000_8%,#000_92%,transparent)]">
        <Marquee pauseOnHover className="[--duration:38s] [--gap:0.75rem]" repeat={3}>
          {Array.from({ length: 8 }, (_, k) => (
            <Poster key={k} i={k + i * 2} className="w-24 sm:w-28" />
          ))}
        </Marquee>
      </div>
    </div>
  )
}

function ContinuePreview() {
  const [ref, i] = useTicker(6, 1000)
  const left = 5 - i
  return (
    <div ref={ref} className="absolute inset-0 grid place-items-center p-7">
      <div className="relative w-full max-w-xs overflow-hidden rounded-xl border border-white/10" style={{ background: "linear-gradient(140deg,#16473c,#3da88a 60%,#a8963d)" }}>
        <div className="aspect-video" />
        <div className="absolute inset-0 bg-gradient-to-t from-black/85 via-black/20 to-transparent" />
        <div className="absolute inset-x-4 bottom-4">
          <p className="text-[11px] text-white/60">Next episode</p>
          <p className="mb-3 text-sm font-semibold text-white">S2 · E4</p>
          <div className="flex items-center gap-3">
            <div className="relative size-9">
              <svg viewBox="0 0 36 36" className="size-9 -rotate-90">
                <circle cx="18" cy="18" r="15" fill="none" stroke="rgba(255,255,255,.2)" strokeWidth="3" />
                <motion.circle
                  cx="18" cy="18" r="15" fill="none" stroke="#fff" strokeWidth="3" strokeLinecap="round"
                  strokeDasharray={94.2}
                  animate={{ strokeDashoffset: 94.2 * (left / 5) }}
                  transition={{ duration: 0.9, ease: "linear" }}
                />
              </svg>
              <span className="absolute inset-0 grid place-items-center text-xs font-semibold text-white tabular-nums">{left}</span>
            </div>
            <div className="h-1 flex-1 rounded-full bg-white/25">
              <div className="h-full w-[96%] rounded-full bg-[#4a7cf7]" />
            </div>
          </div>
        </div>
      </div>
    </div>
  )
}

const checks = ["Reach the server", "Sign-in", "Library API · GET /api/library", "Streaming · Range requests", "Artwork", "Progress sync"]

function CheckPreview() {
  const [ref, i] = useTicker(checks.length + 3, 650)
  return (
    <div ref={ref} className="absolute inset-0 flex items-center justify-center p-7">
      <ul className="w-full max-w-xs space-y-2 rounded-xl border border-white/10 bg-black/40 p-4 font-mono text-[12px]">
        {checks.map((c, k) => (
          <li key={c} className="flex items-center gap-2.5">
            <span className="grid size-4 place-items-center">
              {k < i ? (
                <motion.span initial={{ scale: 0 }} animate={{ scale: 1 }} className="grid size-4 place-items-center rounded-full bg-emerald-500/20 text-emerald-400">
                  <CheckIcon className="size-3" />
                </motion.span>
              ) : k === i ? (
                <LoaderCircleIcon className="size-3.5 animate-spin text-muted-foreground" />
              ) : (
                <span className="size-1.5 rounded-full bg-white/20" />
              )}
            </span>
            <span className={k < i ? "text-foreground/90" : "text-muted-foreground/60"}>{c}</span>
          </li>
        ))}
      </ul>
    </div>
  )
}

const ways = [
  { name: "A folder listing", how: "nginx, Apache or Caddy: no media server at all" },
  { name: "The bundled server", how: "one Python file, for sign-in and synced progress" },
  { name: "Your own app", how: "four routes of the Valo API" },
]

function ServePreview() {
  return (
    <div className="absolute inset-0 flex flex-col justify-center gap-2.5 px-7 pt-7">
      {ways.map((w, k) => (
        <BlurFade key={w.name} inView delay={k * 0.08}>
          <a href="#servers" className="flex items-center gap-4 rounded-xl border border-white/10 bg-black/30 px-4 py-3 transition-colors hover:border-white/20">
            <span className="grid size-7 shrink-0 place-items-center rounded-md bg-primary/15 font-mono text-xs text-primary">{k + 1}</span>
            <span className="text-sm font-medium text-foreground/90">{w.name}</span>
            <span className="ml-auto hidden text-right text-xs text-muted-foreground sm:inline">{w.how}</span>
          </a>
        </BlurFade>
      ))}
    </div>
  )
}

// ---- Infuse-style spec strip: where it runs, where it plays from

export function Specs() {
  const rows: { label: string; items: ReactNode[] }[] = [
    {
      label: "Runs on",
      items: platforms.map((p) => (
        <span key={p.id} className="inline-flex items-center gap-2">
          <PlatformIcon id={p.id} className="size-4 opacity-80" />
          {p.id === "android" ? "Android TV & phones" : p.id === "macos" ? "macOS (experimental)" : p.name}
        </span>
      )).concat(<span key="tizen">Samsung TVs</span>),
    },
    { label: "Plays from", items: ["nginx, Apache & Caddy listings", "Valo's bundled server", "Your own app's API"].map((t) => <span key={t}>{t}</span>) },
  ]
  return (
    <div className="mx-auto max-w-6xl px-4 sm:px-6">
      <div className="divide-y divide-white/[0.07] border-y border-white/[0.07]">
        {rows.map((r, k) => (
          <BlurFade key={r.label} inView delay={k * 0.06}>
            <div className="flex flex-col gap-2 py-5 sm:flex-row sm:items-center sm:gap-8">
              <span className="w-32 shrink-0 font-mono text-xs tracking-[0.14em] text-muted-foreground uppercase">{r.label}</span>
              <div className="flex flex-wrap gap-x-7 gap-y-2 text-[15px] text-foreground/85">{r.items}</div>
            </div>
          </BlurFade>
        ))}
      </div>
    </div>
  )
}

export function Features() {
  return (
    <section id="features" className="relative pt-28 pb-12 sm:pt-36 sm:pb-16">
      <div className="mx-auto max-w-6xl px-4 sm:px-6">
        <SectionHeading index="01" kicker="Features" title={<>A streaming app, <em className="text-primary">for the files you own.</em></>}>
          Valo doesn't host anything. It plays straight from your own server, on your own network.
        </SectionHeading>

        <div className="grid auto-rows-[minmax(0,auto)] gap-4 md:grid-cols-6">
          <Cell
            className="md:col-span-4"
            title="Browse it like a streaming service"
            body="A featured banner and rows for Continue watching, My list, Recently added and every genre. Grids sort and filter, and search finds titles, genres and directors."
          >
            <LibraryPreview />
          </Cell>
          <Cell
            className="md:col-span-2"
            delay={0.08}
            title="Picks up where you left off"
            body="Continue watching on every device, and the next episode starts by itself."
          >
            <ContinuePreview />
          </Cell>
          <Cell
            className="md:col-span-2"
            title="Checks your server"
            body="When you add a server, Valo tests each part of it and tells you what's missing. One click copies a report for whoever runs it."
          >
            <CheckPreview />
          </Cell>
          <Cell
            className="md:col-span-4"
            delay={0.08}
            title="Three ways to serve your media"
            body="Start with the folders you already have, and add sign-in and synced progress when you want them."
          >
            <ServePreview />
          </Cell>
        </div>
      </div>
    </section>
  )
}
